use anyhow::Result;
use clap::{Parser, ValueEnum};
use chrono::{Duration as ChronoDuration, NaiveTime, Timelike};
use rand::Rng;
use rumqttc::{AsyncClient, MqttOptions, QoS};
use serde_json::json;
use std::time::Duration;
use tokio::time::sleep;

/// Weather mode for simulation
#[derive(Clone, Debug, ValueEnum)]
enum WeatherMode {
    Sunny,
    Cloudy,
    Variable,
}

/// Simulate a solar thermal panel and publish metrics over MQTT.
#[derive(Parser, Debug)]
#[command(author, version, about)]
struct Args {
    /// MQTT broker host
    #[arg(long, default_value = "localhost")]
    mqtt_host: String,

    /// MQTT broker port
    #[arg(long, default_value_t = 1883)]
    mqtt_port: u16,

    /// MQTT username (optional)
    #[arg(long)]
    mqtt_user: Option<String>,

    /// MQTT password (optional)
    #[arg(long)]
    mqtt_pass: Option<String>,

    /// MQTT topic to publish to (use {device_id} to include device id)
    #[arg(long, default_value = "sensors/{device_id}/metrics")]
    topic: String,

    /// Device ID to include in payload
    #[arg(long)]
    device_id: String,

    /// Interval between messages in seconds (set 60 for real 1-per-minute)
    #[arg(long, default_value_t = 1.0)]
    interval_seconds: f64,

    /// Number of minutes to simulate (default 1440 = 24h)
    #[arg(long, default_value_t = 1440)]
    minutes: u32,

    /// Start time (HH:MM) for the simulated day (default 06:00 => sunrise)
    #[arg(long, default_value = "06:00")]
    start_time: String,

    /// Ambient temperature (°C) baseline
    #[arg(long, default_value_t = 15.0)]
    ambient_temp: f64,

    /// Weather mode: sunny, cloudy, variable
    #[arg(short, long, value_enum, default_value_t = WeatherMode::Sunny)]
    weather: WeatherMode,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();

    // Prepare MQTT client
    let client_id = format!("sim-{}", args.device_id);
    let mut mqttoptions = MqttOptions::new(client_id, args.mqtt_host.clone(), args.mqtt_port);
    mqttoptions.set_keep_alive(Duration::from_secs(30));
    if let (Some(u), Some(p)) = (args.mqtt_user.as_deref(), args.mqtt_pass.as_deref()) {
        mqttoptions.set_credentials(u, p);
    }
    let (client, mut eventloop) = AsyncClient::new(mqttoptions, 10);

    // topic template
    let topic = args.topic.replace("{device_id}", &args.device_id);

    // Simulation parameters
    let interval = Duration::from_secs_f64(args.interval_seconds.max(0.001));
    let total_minutes = args.minutes;
    let start_naivetime = NaiveTime::parse_from_str(&args.start_time, "%H:%M")
        .unwrap_or_else(|_| NaiveTime::from_hms_opt(6, 0, 0).unwrap());
    // sunrise at start_time, sunset after 12 hours
    let sunrise = start_naivetime;
    let sunset = start_naivetime + ChronoDuration::hours(12);

    // state variables
    let mut rng = rand::thread_rng();
    let mut energy_wh: u64 = 0; // cumulative energy (Wh simulated)
    // initial temps (°C)
    let mut temp_panel = args.ambient_temp; // temp1
    let mut temp_top = args.ambient_temp + 5.0; // temp2
    let mut temp_bottom = args.ambient_temp; // temp3
    let mut pump: i32 = 0; // 0..100
    let mut wifi: i32 = 100;

    println!(
        "Starting simulation device_id='{}', weather={:?}, topic='{}'",
        args.device_id, args.weather, topic
    );
    println!("Simulating {} minutes, interval {}s", total_minutes, args.interval_seconds);

    // spawn eventloop driver for keepalive
    tokio::spawn(async move {
        loop {
            if let Err(e) = eventloop.poll().await {
                eprintln!("MQTT eventloop error (publisher): {:?}", e);
                // continue; rumqttc will handle reconnects internally
            }
        }
    });

    // compute base sun factor function (0..1 by time of day)
    let sun_factor_by_time = |time: NaiveTime| -> f64 {
        let t_min = time.hour() as i32 * 60 + time.minute() as i32;
        let sr_min = sunrise.hour() as i32 * 60 + sunrise.minute() as i32;
        let ss_min = sunset.hour() as i32 * 60 + sunset.minute() as i32;
        if t_min < sr_min || t_min > ss_min {
            return 0.0;
        }
        let relative = (t_min - sr_min) as f64 / (ss_min - sr_min) as f64; // 0..1
        (std::f64::consts::PI * relative).sin().max(0.0) // peaked at noon
    };

    // physical-ish constants
    let panel_gain_max = 60.0; // °C above ambient at perfect sun
    let panel_loss_coeff = 0.05;
    let tank_exchange_coeff = 0.02;
    let pump_flow_coeff = 0.1;
    let energy_panel_max_w = 2000.0;

    // For variable weather: we simulate cloud cover factor evolving smoothly over time.
    // cloud_factor: multiplier for solar radiation in [0.0 .. 1.0]
    // start with full sun for sunny/cloudy base, variable will change
    let mut cloud_factor: f64 = match args.weather {
        WeatherMode::Sunny => 1.0,
        WeatherMode::Cloudy => 0.35, // typical cloudy day ~35% of sun
        WeatherMode::Variable => 0.8, // start fairly sunny but will vary
    };

    // For variable mode we keep a slow-changing baseline and a faster jitter to represent passing clouds
    let mut cloud_baseline = cloud_factor; // baseline that slowly wanders
    // jitter scale for fast cloud passing
    let jitter_scale = 0.25_f64;

    // Main simulation loop (one simulated minute per iteration; publish interval can be different)
    for minute_idx in 0..total_minutes {
        // sample time
        let sample_time = NaiveTime::from_hms_opt(start_naivetime.hour(), start_naivetime.minute(), 0).unwrap()
            + ChronoDuration::minutes(minute_idx as i64);

        let sun = sun_factor_by_time(sample_time); // base solar geometry 0..1

        // Update cloud_factor according to weather mode
        match args.weather {
            WeatherMode::Sunny => {
                // small occasional flicker
                cloud_factor = 0.95 + rng.gen_range(0.0..0.05);
            }
            WeatherMode::Cloudy => {
                // mostly low, with small variations
                cloud_factor = 0.25 + rng.gen_range(0.0..0.25);
            }
            WeatherMode::Variable => {
                // baseline slowly wanders (simulate day-scale changes)
                let drift = rng.gen_range(-0.005..0.005);
                cloud_baseline = (cloud_baseline + drift).clamp(0.2, 1.0);
                // fast jitter (clouds passing)
                let jitter = rng.gen_range(-jitter_scale..jitter_scale) * rng.r#gen::<f64>().abs();
                cloud_factor = (cloud_baseline + jitter).clamp(0.05, 1.0);
            }
        }

        // Effective sun after clouds
        let effective_sun = sun * cloud_factor; // 0..1

        // Panel temperature target: ambient + effective_sun * panel_gain_max
        let target_panel = args.ambient_temp + effective_sun * panel_gain_max;
        // update panel temp (inertia + noise)
        temp_panel += (target_panel - temp_panel) * 0.15;
        temp_panel += rng.gen_range(-0.2..0.2);

        // Pump logic (same as before): pump increases when panel hotter than bottom
        let temp_diff = temp_panel - temp_bottom;
        let desired_pump = if temp_diff > 0.5 {
            ((temp_diff * 12.5).round() as i32).clamp(0, 100)
        } else {
            0
        };
        let pump_delta = (desired_pump - pump).clamp(-5, 5);
        pump = (pump + pump_delta).clamp(0, 100);

        // Heat exchanges
        let flow_effect = (pump as f64 / 100.0) * pump_flow_coeff;
        let panel_to_top_delta = (temp_panel - temp_top) * (0.12 + flow_effect);
        temp_top += panel_to_top_delta;
        let top_bottom_delta = (temp_top - temp_bottom) * tank_exchange_coeff;
        temp_bottom += top_bottom_delta * 0.5;
        temp_top -= top_bottom_delta * 0.5;

        // natural cooling
        temp_top += (args.ambient_temp - temp_top) * panel_loss_coeff;
        temp_bottom += (args.ambient_temp - temp_bottom) * (panel_loss_coeff * 0.5);

        // energy accumulation (proportional to effective_sun)
        let produced_wh = (energy_panel_max_w * effective_sun) * (1.0 / 60.0);
        let pump_bonus = if pump > 0 { (pump as f64 / 100.0) * 0.1 * produced_wh } else { 0.0 };
        energy_wh = energy_wh.saturating_add(((produced_wh + pump_bonus).round() as u64).max(0));

        // wifi fluctuation
        wifi = (wifi + rng.gen_range(-2..=2)).clamp(30, 100);

        // Build payload
        let payload = json!({
            "device_id": args.device_id,
            "energy": energy_wh,
            "temp1": (temp_panel * 10.0).round() / 10.0, // panel
            "temp2": (temp_top * 10.0).round() / 10.0,   // top of tank
            "temp3": (temp_bottom * 10.0).round() / 10.0, // bottom of tank
            "pump1": pump,
            "pump2": 0,
            "wifi": wifi
        });

        let payload_text = serde_json::to_string(&payload)?;

        // publish
        match client.publish(&topic, QoS::AtMostOnce, false, payload_text.clone()).await {
            Ok(_) => {
                println!(
                    "[{:02}:{:02}] published (sun={:.2} cloud={:.2}) : {}",
                    sample_time.hour(),
                    sample_time.minute(),
                    sun,
                    cloud_factor,
                    payload_text
                );
            }
            Err(e) => {
                eprintln!("Publish error: {:?}", e);
            }
        }

        // Wait interval
        sleep(interval).await;
    }

    println!("Simulation finished ({} samples).", total_minutes);
    Ok(())
}
