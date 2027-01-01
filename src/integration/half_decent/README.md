# Half Decent Scale

The Half Decent Scale from Decent Espresso can share its readings over
WiFi. gbs-anywhere can read them and report each shot by itself: the time
from the first drops in the cup to the flow stopping, and the weight in the
cup. Nothing needs to be typed, and the Decent app keeps working alongside.

## Set it up

1. The scale needs firmware 3.0 or newer. Turn WiFi on: hold **O** and
   **▢** together until "HDS Setup" shows, then **Setup → Connections →
   WiFi** (older firmware: **WiFi settings → WiFi on/off**). Exit and
   restart the scale.
2. With no WiFi saved, the scale opens its own network `DecentScale`
   (password `12345678`). Join it, open `http://192.168.1.1` and enter your
   home WiFi (2.4 GHz, like the grinder).
3. Find the scale's IP address in your router and give it a DHCP
   reservation, as for the computer running gbs-anywhere.
4. In the app: Status → Machine integrations → **+** → **Half Decent
   Scale**, and enter that address, e.g. `192.168.1.40`. Outside Docker the
   scale's own name `hds.local` usually works too; inside Docker, use the IP.

Or on the command line / in Docker, with the `docker run` from
[Run it](../../../README.md#run-it) (adding it in the app is simpler, and an
integration set up this way can be moved there later):

```sh
docker run -d --name gbs-anywhere --restart unless-stopped \
  -p 80:80 -v gbs-anywhere:/data \
  -e HDS_HOST=192.168.1.40 ghcr.io/skamba/gbs-anywhere
```

| setting | flag | env | default |
|---|---|---|---|
| Scale IP address | `--hds-host` | `HDS_HOST` | off (`hds.local` when added in the app and left empty) |

## How it works

With **Shot without the knob press** turned on, an E64 WS works like an E65/E80
GbS here: what happens at the knob press happens when the Grind-by-Sync grind
ends.

After the knob press (on an E65/E80 GbS: after the Grind-by-Sync grind),
gbs-anywhere tares the scale, waits for a steady weight, then for the first
drops. The shot ends when the weight stops rising; the time from the first
drops to that moment and the coffee in the cup go to the grinder a few
seconds later.

- **Times start at the first drops, not at pump start.** They come out
  shorter than a timer started with the pump, by the time before coffee
  reaches the cup. Set your recipes' target times to match.
- **Put the cup on before the coffee comes.** Placing or lifting the cup is
  recognised and not counted as coffee; press the knob (on an E65/E80 GbS:
  finish the grind) and start the shot before the first drops reach the
  cup.
- **A pause is not the end.** The shot only ends once at least half the
  recipe weight is in the cup, so the flow pausing after pre-infusion is
  timed as part of the shot.
- **Lifting the cup ends the shot** at the last moment coffee was flowing.
- **The scale is tared at the knob press** (on an E65/E80 GbS: when the
  Grind-by-Sync grind ends), so its display counts the coffee from zero.
  Put the cup on before then. Avoid taring during the shot.
- **Only while the grinder waits for the shot,** after a knob press (on an
  E65/E80 GbS: after the Grind-by-Sync grind). Weighing at other times is
  never reported.
- **Wait for the report before you grind again.** A grind while the coffee
  still runs is the one the grinder waits for from then on. The shot is then
  usually not reported, and a slow one, or one that pauses just then, can be
  reported in part for the new grind.
- **Not tested with an E65/E80 GbS yet.**
- **The scale still switches itself off.** A connected app keeps the scale
  awake, so gbs-anywhere only connects while the grinder waits for the
  shot, until it is reported. If the scale is off by then, turn it on:
  gbs-anywhere looks for it every few seconds while the grinder waits and
  watches the shot without the tare, once the weight has been steady for
  3 s. A scale found while coffee is already flowing reports nothing for
  that shot (type it in the app), rather than the rest of it as all of it.
- Up to four apps can read the scale at once.

## Official logo

The app shows a generic scale glyph, because vendor logos are trademarks
and are not shipped. To show your own, put a monochrome `half_decent.svg`
or `.png` (transparent background) you are allowed to use in a directory
and pass `-v /that/dir:/icons:ro -e ICONS_DIR=/icons`; the app tints it to
match.
