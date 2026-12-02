# Real-computer checks and balance data

The game has been tested on virtual screens and software rendering only. These steps need a real
graphics card. Nothing here is sent anywhere: the files stay on your computer until you share them.

## Files the game writes

Both live in the BusManager config folder (`%APPDATA%\BusManager`, `~/Library/Application Support/BusManager`,
`~/.config/BusManager`).

| File | What it holds |
|------|---------------|
| `gpu-report.txt` | Graphics card, driver, graphics API, window size and frame statistics. Refreshed every minute while playing, or press **Options → Graphics report → Save report**. |
| `balance-log.csv` | One line per finished game day: version, mode, day, money, income, running costs, profit, passengers, buses, lines, average and low FPS. |

## Checklist (about 15 minutes per computer)

1. Start a new game in a big city, build 3 lines and buy 10+ buses.
2. Let it run through a full night and a day at speed x4.
3. Check the look: night lighting, headlights, shadows on buses and stops, no flickering road markings, no black or magenta surfaces.
4. Open the depot, an external depot hall and the paint studio. Check the people walk and the liveries show.
5. Open **Options → Save report** and keep the file.
6. If the game did not start or looked broken, switch **Graphics API** (Automatic → Vulkan → DirectX 12) and restart. The game falls back to Automatic by itself if a chosen API failed to start.
7. Send `gpu-report.txt` (and `balance-log.csv` if you played a few days) on Discord or as a GitHub issue.

## What good looks like

* Average 60 fps or more with vsync on; slowest 1% above 30 fps.
* Frames slower than 33 ms: under 1% of the frames.
* Windows: test both DirectX 12 and Vulkan. macOS: Metal only. Linux: Vulkan; OpenGL drivers are not supported.

## Tuning the economy

Play 10–20 days in each mode and look at `balance-log.csv`:

* Profit per day should be positive for a sensible network by day ~5 in Casual, ~10 in Realistic.
* Passengers per bus per day far above or below the other lines means a stop or fare is mis-tuned.
* Money going negative twice in the first 10 days in Realistic means the start money or running costs are too harsh.

Put the numbers in a GitHub issue with the mode and the city, and the constants in `economy` can be adjusted.
