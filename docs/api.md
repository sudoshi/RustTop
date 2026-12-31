# RustTop API

RustTop's HTTP API is disabled by default. It runs in headless mode when explicitly enabled with `--api` or `[api].enabled = true`.

For a dashboard of computers on your local network, use the [paired LAN agent](lan.md). It has its own port and per-viewer permissions. Opening `rust_top --lan` bypasses the API setting. Pairing never requires an HTTP token.

## Start

```bash
rust_top --api --api-addr 127.0.0.1:9977 --api-token="$RUSTTOP_API_TOKEN"
```

All metric-bearing endpoints require a bearer token. Non-loopback binds are allowed only when a token is configured:

```bash
rust_top --api --api-addr 0.0.0.0:9977 --api-token="$RUSTTOP_API_TOKEN"
curl -H "Authorization: Bearer $RUSTTOP_API_TOKEN" http://127.0.0.1:9977/api/v1/snapshot
```

## Config

```toml
[api]
enabled = false
address = "127.0.0.1:9977"
token = "local-development-token"
```

## Endpoints

| Endpoint | Auth | Content type | Description |
| --- | --- | --- | --- |
| `GET /health` | No | `application/json` | API health, version, and schema metadata. |
| `GET /api/v1/snapshot` | Required | `application/json` | Versioned current system snapshot. |
| `GET /api/v1/alerts` | Required | `application/json` | Active sustained-threshold alerts. |
| `GET /metrics` | Required | `text/plain; version=0.0.4` | Prometheus text metrics. |

## Examples

Get collector health:

```bash
curl http://127.0.0.1:9977/health
```

Get top CPU processes:

```bash
curl -s -H "Authorization: Bearer $RUSTTOP_API_TOKEN" http://127.0.0.1:9977/api/v1/snapshot \
  | jq '.top_processes | sort_by(.cpu_usage) | reverse | .[:5]'
```

Watch active alerts:

```bash
watch -n 2 'curl -s -H "Authorization: Bearer $RUSTTOP_API_TOKEN" http://127.0.0.1:9977/api/v1/alerts | jq .alerts'
```

Scrape Prometheus metrics:

```bash
curl -H "Authorization: Bearer $RUSTTOP_API_TOKEN" http://127.0.0.1:9977/metrics
```

## GPU and sensor fields

The 0.9.0 snapshot and JSON export retain the v1 envelope. Adapt consumers that previously assumed numeric GPU fields on every adapter.

- Use `gpus[].id` for device identity within a session. The name can repeat. `usage_percent`, `vram_used` and `vram_total` can now be `null` when a counter is unavailable. Measured zero still means zero. Dedicated memory and `shared_bytes` are in bytes. Fan speed is reported in `fan_rpm` or `fan_percent` according to the source. Clock frequency is in `clock_mhz`.
- The Prometheus gauge `rusttop_gpu_usage_percent` includes both `device` and `id` labels. Missing values produce no series for that sample. Adjust queries that depend on an exact set of labels.
- GPU temperature and VRAM alert keys now contain the adapter ID. Sensors have an `id` formed from the label and its occurrence in provider order. This prevents equal labels from sharing a timer. Treat alert keys as opaque. IDs may change after device discovery or a restart.
- `--no-gpu` or `[panels] gpu = false` leaves the GPU array empty for the API and exports. The [hardware matrix](gpu-support-matrix.md) describes platform coverage.
