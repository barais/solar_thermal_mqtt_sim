# Solar Thermal MQTT Simulator

A lightweight **Rust-based simulator** that generates realistic telemetry data for a **solar thermal panel system** and publishes it to an **MQTT broker**.  
It can emulate different weather conditions (`sunny`, `cloudy`, `variable`) and simulates a full day of operation (or any duration you choose).

This project aims at generating data for this [project: a backend using grafana, timescaledb and rmqtt](https://github.com/barais/rmqttconnector)

---

## 🧭 Overview

This simulator generates synthetic data resembling a solar thermal panel system installed on a rooftop:

| Field   | Description |
|----------|-------------|
| `device_id` | Unique device identifier (provided as a program argument) |
| `energy` | Cumulative energy generated (Wh equivalent, simulated) |
| `temp1` | Panel temperature (°C) |
| `temp2` | Top of tank temperature (°C) |
| `temp3` | Bottom of tank temperature (°C) |
| `pump1` | Pump power (0–100%) — starts when the panel is hotter than the tank bottom |
| `pump2` | Always 0 (reserved) |
| `wifi` | Simulated Wi-Fi signal quality (0–100%) |

---

## 🌦️ Weather Modes

The simulator can model different types of days:

| Mode | Description |
|------|--------------|
| `sunny` | Clear sky, strong solar gain, stable temperatures |
| `cloudy` | Overcast day, weak solar gain |
| `variable` | Mixed day with passing clouds and dynamic variations |

---

## ⚙️ Features

✅ MQTT publishing with optional username/password  
✅ Configurable message interval (e.g. every minute or faster for testing)  
✅ Continuous or fixed-duration simulation  
✅ Temperature and pump dynamics with realistic inertia  
✅ Cloud coverage simulation for realistic solar variation  
✅ Built with `tokio` (asynchronous) and `rumqttc`  

---

## 🚀 Installation

### Prerequisites
- Rust (≥ 1.70)
- Cargo
- A running MQTT broker (e.g. [Mosquitto](https://mosquitto.org/))

### Build

```bash
git clone https://github.com/your-username/solar_thermal_mqtt_sim.git
cd solar_thermal_mqtt_sim
cargo build --release
```
The binary will be located at:
**target/release/solar_thermal_mqtt_sim**

## 🧩 Command Line Options

```bash
Usage: solar_thermal_mqtt_sim [OPTIONS] --device-id <DEVICE_ID>

Options:
  --mqtt-host <MQTT_HOST>          MQTT broker host (default: localhost)
  --mqtt-port <MQTT_PORT>          MQTT broker port (default: 1883)
  --mqtt-user <MQTT_USER>          MQTT username (optional)
  --mqtt-pass <MQTT_PASS>          MQTT password (optional)
  --topic <TOPIC>                  MQTT topic (default: sensors/{device_id}/metrics)
  --device-id <DEVICE_ID>          Device identifier (UUID or name)
  --interval-seconds <SECONDS>     Interval between messages (default: 1.0)
  --minutes <MINUTES>              Number of minutes to simulate (default: 1440)
  --start-time <HH:MM>             Simulated start time (default: 06:00)
  --ambient-temp <TEMP>            Ambient temperature in °C (default: 15.0)
  -w, --weather <MODE>             Weather mode: sunny | cloudy | variable (default: sunny)
  -h, --help                       Show help
  -V, --version                    Show version
```

## 🧪 Examples

### ☀️ Simulate a full sunny day (accelerated 1s per sample)

```bash
./target/release/solar_thermal_mqtt_sim \
  --device-id "solar-001" \
  --weather sunny \
  --interval-seconds 1 \
  --minutes 1440 \
  --mqtt-host localhost\
  --mqtt-user mqtt\
  --mqtt-pass password
```

### ☁️ Simulate a cloudy day (low panel temperature)

```bash
./target/release/solar_thermal_mqtt_sim \
  --device-id "solar-001" \
  --weather cloudy \
  --interval-seconds 1 \
  --minutes 1440 \
  --mqtt-host localhost \
  --mqtt-user mqtt \
  --mqtt-pass password
```


### 🕒 Real-time simulation (1 message per minute)


```bash
./target/release/solar_thermal_mqtt_sim \
  --device-id "solar-001" \
  --weather variable \
  --interval-seconds 60 \
  --minutes 1440 \
  --mqtt-host localhost \
  --mqtt-user mqtt \
  --mqtt-pass password
```

### 📡 Example MQTT Message

```json
{
  "device_id": "solar-001",
  "energy": 442120,
  "temp1": 53.7,
  "temp2": 38.1,
  "temp3": 31.9,
  "pump1": 78,
  "pump2": 0,
  "wifi": 97
}
```


Published to topic:

**sensors/solar-001/metrics**

## 🧰 Technologies Used

- Rust — High-performance, memory-safe language
- Tokio — Asynchronous runtime
- rumqttc — MQTT client
- serde / serde_json — JSON serialization
- clap — Command-line parsing
- rand / chrono — Randomness & time handling

## 📜 License

MIT License © 2025 — Created for IoT and data simulation experiments.
