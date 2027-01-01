# gbs-anywhere

Grind-by-Sync for the Mahlkönig **E64/E65/E80** GbS grinders
(**E64 WS, E65W, E65T, E80W, E80T**) with any espresso machine

With Grind-by-Sync (GbS), the grinder sets its grind by itself: after each
shot it compares the time with the recipe's target and adjusts. Normally that
needs a connected espresso machine to report the shot: Mahlkönig's own Xenia
for the E64 WS, or one of the few supported machines for the E65/E80 GbS.

gbs-anywhere takes that machine's place, so you can use your own:

<p align="center">
  <img src="https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/shot-loop.svg" width="420" alt="A loop of four steps: 1. Grind with a GbS recipe. 2. Pull the shot, time it and weigh it. 3. Send both on your phone. 4. The grinder adjusts for the next shot.">
</p>

An [integration](#integrations) can report the time and weight for you.

It runs on a computer that stays on, such as a Raspberry Pi, NAS or PC. A
phone can't run it; it only opens the app's web page.

Tested with the E64 WS and the E65W GbS; the other E65/E80 GbS models offer
the same Local WiFi pairing.

> Not affiliated with Mahlkönig or Hemro.

## Documentation

The **[wiki](https://github.com/Skamba/gbs-anywhere/wiki)** has the step-by-step guides, with recordings of the app:

| I want to | Page |
|---|---|
| install or update it on a PC, server, NAS or Raspberry Pi | [Installation](https://github.com/Skamba/gbs-anywhere/wiki/Installation) |
| connect an E64 WS | [E64 WS](https://github.com/Skamba/gbs-anywhere/wiki/E64-WS) |
| pair an E65W, E65T, E80W or E80T GbS | [E65 and E80 GbS](https://github.com/Skamba/gbs-anywhere/wiki/E65-and-E80-GbS) |
| enter shots, read the history, change settings | [App guide](https://github.com/Skamba/gbs-anywhere/wiki/App-guide) |
| have shots reported by themselves | [La Marzocco cloud](https://github.com/Skamba/gbs-anywhere/wiki/La-Marzocco-cloud), [Half Decent Scale](https://github.com/Skamba/gbs-anywhere/wiki/Half-Decent-Scale) |
| fix a problem | [Installation](https://github.com/Skamba/gbs-anywhere/wiki/Installation#if-it-doesnt-work), [E64 WS](https://github.com/Skamba/gbs-anywhere/wiki/E64-WS#if-it-doesnt-work), [E65/E80 pairing](https://github.com/Skamba/gbs-anywhere/wiki/E65-and-E80-GbS#if-pairing-doesnt-work), [E65/E80 shots](https://github.com/Skamba/gbs-anywhere/wiki/E65-and-E80-GbS#if-shots-dont-arrive) |

The wiki describes the latest release. This README is the short version and
the reference for the [options](#options) and the [API](#control-api); the
[changelog](CHANGELOG.md) lists what changed.

## Run it

**Easiest, with no command line: a Raspberry Pi** with the ready-made SD card
from [gbs-anywhere-pi](https://github.com/Skamba/gbs-anywhere-pi), also if you
have no computer that stays on yet:
[what to buy and do](https://github.com/Skamba/gbs-anywhere/wiki/Installation#raspberry-pi).
The app is then at `http://gbs-anywhere.local/`.

**With Docker**, on any computer (amd64 or arm64) on the same network as the
grinder:

```sh
docker run -d --name gbs-anywhere --restart unless-stopped \
  -p 80:80 -v gbs-anywhere:/data ghcr.io/skamba/gbs-anywhere
```

Keep the `/data` volume: it holds what you set up in the app, the shot
history and the E65/E80 pairing. `latest` is the newest release; pin one with
e.g. `:0.5`, or follow `:nightly`, built each night from `main`.

**Without Docker**, on 64-bit Raspberry Pi OS, Debian 12 or newer, or Ubuntu
24.04 or newer, install the Debian package from the
[latest release](https://github.com/Skamba/gbs-anywhere/releases/latest)
([steps](https://github.com/Skamba/gbs-anywhere/wiki/Installation#without-docker)). Each release also has the plain
binary (`gbs-anywhere-<version>-linux-<arch>.tar.gz`), for other Linux
systems with glibc 2.36 or newer.

Then open `http://<the computer's IP>/` on your phone, for example
`http://192.168.1.20/`, and tap **Set up grinder ›** on the Start tab. It
asks which grinder you have and takes you through its steps.

- Tell your router to always give the computer the same address (a "DHCP
  reservation").
- An **E64 WS** connects to the computer on port 80, so that port must be free and
  allowed in the firewall.
- gbs-anywhere connects to an **E65/E80 GbS** (on its port 30001), so give
  the grinder a reservation too. The app can then run on
  [another port](https://github.com/Skamba/gbs-anywhere/wiki/Installation#port-80-is-already-in-use).

More on each kind of computer, updating and backups:
[Installation](https://github.com/Skamba/gbs-anywhere/wiki/Installation).

### Set up the E64 WS

The E64 WS uses 2.4 GHz WiFi only. On the grinder: **Connectivity → Machine To Machine → Enable Xenia**, then
**Configuration → Edit Host** and enter the computer's IP address. Turn on
**Enable GbS** in your recipe. Step by step, with help if it doesn't work:
[E64 WS](https://github.com/Skamba/gbs-anywhere/wiki/E64-WS).

### Set up an E65/E80 GbS

Pair once: **Set up grinder ›** in the app takes you through it, and the
grinder restarts on the way, which takes about 4 minutes. Turn on
**Enable GbS** in your recipe. Step by step, with help if it doesn't work:
[E65 and E80 GbS](https://github.com/Skamba/gbs-anywhere/wiki/E65-and-E80-GbS).

## Pull a shot

<p align="center">
  <img src="https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/enter-shot-e65.webp" width="280" alt="The app during a shot with an E65/E80 GbS: it notices the grind, you enter 24 seconds and 36 grams and tap Send, and it says the shot was 4 seconds too fast, so finer next time.">
</p>

Grind with a GbS recipe (on an E64 WS, press the knob when it asks for it and
start the shot right away). Time the shot from pump start, weigh the cup,
enter both and tap **Send**. Without a weight, the recipe's weight is used.

The grinder doesn't learn from every shot:

- **E64 WS:** Shots of 10 s or less and over 80 s are ignored.
- **E65/E80 GbS:** The grinder adjusts only from a shot over 10 s and within
  15 s of the recipe's **Brew Time** (for 28 s: over 13 s, up to 43 s; for
  20 s: over 10 s, up to 35 s). It can't take a time over 65.5 s: a longer
  shot reaches it as 65.5 s, or as cancelled when the recipe's **Brew Time**
  is so long that it would adjust from that. The History keeps the time you
  measured.
- Neither adjusts from an aborted shot.

**Without the knob press (E64 WS, experimental):** turn on **Shot without the
knob press** under **Status → Settings**, and each Grind-by-Sync grind starts
the shot by itself, as on an E65/E80. Pull the shot and report it; there is no
need to touch the knob. This has not been tried on a real grinder yet, so
please [say how it went](https://github.com/Skamba/gbs-anywhere/issues). It is
off unless you turn it on, and may still change.

- **Check the grinder.** The app can't see whether the grinder counted the
  shot: it says it was sent either way. After a shot that was clearly too fast
  or too slow, the grinder should show a new grind setting. If it doesn't,
  turn this off and press the knob as before.
- Expect the grinder's message to press the knob to stay on its screen, also
  after the shot. Pressing it during the shot is fine: it is still the same
  shot, and the app's timer starts over. Pressing it after the shot asks for
  another one; if you don't want that, tap **Abort shot**.
- The grinder takes a shot only within 5 minutes of the grind. The app waits
  for it as long as **Time to pull the shot** says, but at most 4:50. After
  that the shot ends as a timeout, and the grinder keeps its setting.
- The first shot reported after a grind counts for it, so don't report a
  rinse. An integration reports the first coffee it sees.
- If you grind again before the shot is reported, the shot counts for the
  newer grind, as below.

If you grind again on an E65/E80 before the shot is reported, the shot counts
for the newer grind, and the History lists the earlier one as **Discarded**.
The [App guide](https://github.com/Skamba/gbs-anywhere/wiki/App-guide) covers the rest of the app: aborting a shot,
the history, the log and the settings.

## Integrations

An *integration* reports the shot's time and weight by itself. It is
optional: entering the numbers on your phone needs no setup and keeps working
next to it. The first report counts.

| integration | reads | setup | reference |
|---|---|---|---|
| La Marzocco cloud | time and weight from a connected La Marzocco's coffee log | [wiki](https://github.com/Skamba/gbs-anywhere/wiki/La-Marzocco-cloud) | [flags, how it works](src/integration/la_marzocco/README.md) |
| Half Decent Scale | time from first drops and weight, from a Half Decent Scale over WiFi | [wiki](https://github.com/Skamba/gbs-anywhere/wiki/Half-Decent-Scale) | [flags, how it works](src/integration/half_decent/README.md) |

Add one in the app under **Status → Machine integrations → +**; up to 16 can
run at once. Flags and environment variables work too, and the app can take
such an integration over later (**Edit → Move into the app**). From then on
its flags are ignored for as long as it is in the app.

To add support for another machine or scale, see
[CONTRIBUTING.md](CONTRIBUTING.md).

**On an ESP32-S3 instead of a computer:**
[gbs-anywhere-esp32](https://github.com/zpmdd/gbs-anywhere-esp32) is a
separate, experimental firmware for an E65/E80 GbS with shots from La Marzocco
cloud. It is a community project and not part of this repository; please
report its issues there.

## Network and privacy

gbs-anywhere is for your home network. **The app has no login**: anyone on
your network who can open it can report shots, change integrations and
settings, and read the log. So don't make it reachable from the internet (no
port forwarding to it). Passwords are never sent back.
[SECURITY.md](SECURITY.md) has the details.

- **One network only.** `-p 80:80` opens the port on every network the
  computer is on. On a NAS or server with more than one,
  `-p 192.168.1.20:80:80` keeps it to the home network.
- **Host names.** The app opens by the computer's IP address or a
  home-network name: one without a dot, or ending in `.local`, `.localhost`,
  `.lan`, `.home`, `.home.arpa`, `.internal`, `.localdomain` or `.fritz.box`.
  Any other name, such as a Tailscale name like `gbs.tail1234.ts.net`, needs
  `--allow-host` with the name in full. Behind a reverse proxy, pass the
  `Host` header through and allow the proxy's name the same way.
- **Update check.** gbs-anywhere asks GitHub for its latest release a minute
  after it starts, once a day, and when you open the **Status** tab or tap
  **Check now** (at most once a minute). GitHub sees the request like any
  other, including your IP address; it carries nothing but the gbs-anywhere
  version. Turn it off under **Status → Settings** or with
  `--update-check off`. It goes through a proxy if `HTTPS_PROXY` is set; the
  link to an E65/E80 grinder never does.

## Options

Everything needed day to day can be set in the app: the grinder's address,
the shot window, the shot without the knob press (which has no flag), the
update check and integrations. A value set there is saved in the settings file
and wins over its flag; **Use start setting** goes back to the flag
([how settings work](https://github.com/Skamba/gbs-anywhere/wiki/App-guide#check-the-status-tab)).

Extra flags go after the image name (Docker), in `GBS_ANYWHERE_ARGS` in
`/etc/default/gbs-anywhere` (Debian package) or after `--` (cargo).
An environment variable that is empty counts as not set. Environment variables go before the image name with `-e`, or in that same
file. A flag given again wins over the one before (lists such as
`--allow-host` add up instead), so `--control 0.0.0.0:8787` there turns on
the control address the image and the package turn off (with Docker, publish
its port too, e.g. `-p 192.168.1.20:8787:8787`):

| flag | default | what |
|---|---|---|
| `--shot-window-s <s>` | 180 | give up on a shot with no numbers after this long (30 to 3600, as in the app; 0 waits forever); **Time to pull the shot** set in the app wins; `--brew-timeout-s`, its name until 0.2.1, still works |
| `--config <file>` | off (Docker: `/data/gbs-anywhere.json`, package: `/var/lib/gbs-anywhere/gbs-anywhere.json`) | settings file for what is set up in the app (integrations, settings, integrations moved from the command line); the shot history (`history.json`) is kept next to it; also `CONFIG_FILE` |
| `--icons <dir>` | off | serve `<integration id>.svg/.png` from here instead of the built-in glyphs; also `ICONS_DIR` |
| `-l, --log <file>` | off | append every E64 WS request and the reply to a file, readable by its owner only; past 4 MiB it moves to `<file>.1` (replacing the one there) and starts over |
| `-p, --ports <list>` | 80 | ports to serve on, comma-separated; the E64 WS polls port 80 |
| `-b, --bind <addr>` | `0.0.0.0` | address to serve those ports on |
| `--control <addr>` | `127.0.0.1:8787` (Docker and package: `off`) | a second address for the app and its API, besides the ports above; `off` turns it off |
| `--no-stdin` | off (Docker and package: on) | no console prompt, for running as a service |
| `--allow-host <names>` | off | also open the app by these host names, each in full (e.g. `gbs.tail1234.ts.net`), comma-separated; `*` alone allows any name, even that of a web page that re-points its own name to this address; the IP address and home-network names always work; also `ALLOW_HOST` |
| `--finishing-hold-s <s>` | 6 | how long the machine shows a shot as finishing before it is ready again, 3 to 60: the E64 WS polls every 2 s and takes the shot only from a poll that sees it finish, and the next shot waits for it; while an E64 WS's polls are away (a WiFi drop), the shot stays finishing until one sees it, at most a minute longer |
| `--serial <sn>` | built in | the machine serial number the E64 WS is shown |
| `--accept-browser-headers` | off | let requests with browser headers reach the E64 WS's routes; only if the log says your E64 WS was refused (then please report it) |
| `--grinder <host>` | off | pair with this E65/E80 GbS over its Local WiFi; also `GRINDER_HOST`; an address set in the app wins |
| `--grinder-pairing-file <file>` | `grinder-pairing.json` next to `--config`; off without `--config` | keeps that pairing, and a pairing request still open, across restarts; also `GRINDER_PAIRING_FILE` |
| `--grinder-pairing-id <id>` | off | the Pairing ID the grinder shows, used when none is saved or the grinder refuses the saved one (the app's setup can take it too); also `GRINDER_PAIRING_ID` |
| `--update-check <on\|off>` | on | look for a newer release once a day (see [Network and privacy](#network-and-privacy)); also `UPDATE_CHECK`; a choice made in the app wins |
| `--lm-*` | off | La Marzocco cloud, see [its README](src/integration/la_marzocco/README.md) |
| `--hds-*` | off | Half Decent Scale, see [its README](src/integration/half_decent/README.md) |

`gbs-anywhere --help` lists the rest, such as `--no-app`.

Without Docker you can also type the shot into the console: `30 36` means
30 s, 36 g. `h` lists the other commands.

## Control API

Scripts and other front ends can use the app's JSON API on the same port,
e.g. `POST /api/shot/result` with `{"time_s":30,"weight_g":36}`, or follow
`GET /api/events/stream` (reconnected with `Last-Event-ID`, it first sends
the events missed meanwhile; event numbers start over when gbs-anywhere
restarts, which `server.boot_id` in `/api/state` tells). All routes are listed in
[`src/server/control_api.rs`](src/server/control_api.rs).
`GET /api/state` comes in groups (`shot`, `grinder`, `machine`,
`integrations`, `settings`, `update`, `server`), and an error replies
`{"error":"<sentence>","code":"<code>"}`, with a fixed `code` to match on.
To target a specific shot, take `shot.id` from the running state and append
`?shot_id=ID` to `/api/shot/result` or `/api/shot/abort`. The server returns
HTTP 409 with `shot_ended` if that shot has ended. Without the parameter
the action applies to whichever shot is running.

The same goes for the rest: match on the codes (`code`, `cause`, `kind`,
`state`, `phase`, and `problem_cause` for an E65/E80 link's last problem);
`reason`, `detail`, `problem` and `error` are English words for people.
Lengths and ages are measured on the server, so they hold when its clock
is not set: each event and log line says how long ago it happened
(`age_ms`), a running shot how long it has run (`shot.phase_age_ms`), and
`shot_reported`, `shot_aborted` and the history how long a brew ran
(`running_ms`). `shot_reported` and the history also name the
integration that reported a shot (`integration_id`).
Coming from 0.2.1, whose names were different, the
[changelog](CHANGELOG.md#changed-breaking) lists what was renamed.

A web page opened on a phone in your network cannot use the API: it answers
only to home-network host names and refuses changes requested from other
sites, and the grinder's routes refuse changes from browsers. Such a page
can at most read the machine state the grinder polls, which holds nothing
private.

## Build and contribute

With Rust installed, `cargo run --release -- --config gbs-anywhere.json` runs
it from source. On Linux, port 80 needs root or `CAP_NET_BIND_SERVICE` (or
pick another port with `-p`, for an E65/E80). Unlike the image, it also has
the console prompt and a second copy of the app and API on `127.0.0.1:8787`,
for this computer only.

`cargo build --release` builds `target/release/gbs-anywhere`,
`docker build -t gbs-anywhere .` the image, and
`docker run --rm -v "$PWD:/src" -w /src rust:1-bookworm sh packaging/build-release.sh`
the release tarball and Debian package in `dist/`. [CONTRIBUTING.md](CONTRIBUTING.md)
covers the checks, the conventions and adding an integration.

## License

Copyright 2026 Skamba and the gbs-anywhere contributors.

[GNU AGPL v3 or later](LICENSE): anyone, cafés included, may use, change and
share it. If you share a changed version, or let other people use one over a
network, you must offer them its source code under the same license.

The image and the Debian package also carry the licenses of the Rust
crates built into them, in `/usr/share/doc/gbs-anywhere/THIRD-PARTY-NOTICES`
(`docker cp gbs-anywhere:/usr/share/doc/gbs-anywhere/THIRD-PARTY-NOTICES .`
copies it out of the container); the release tarballs have it next to the
binary. From source, `cargo about generate about.hbs` prints the same
list, with [cargo-about](https://github.com/EmbarkStudios/cargo-about)
installed.
