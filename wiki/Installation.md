Run gbs-anywhere on a computer that stays on whenever you make coffee. A
phone can't run it; it only opens the app's web page. After installing,
connect your [E64 WS](E64-WS) or [E65/E80 GbS](E65-and-E80-GbS).

## Choose where to run it

**Not sure, or never used Docker?** Take a
[Raspberry Pi with the ready-made SD card image](#raspberry-pi). It needs no
commands, screen or keyboard.

| Your device | Typical setup |
|---|---|
| [Desktop PC](#desktop-pc) | Windows or macOS; keep it awake while brewing |
| [Server](#server) | Always-on Linux server or mini PC with Docker Engine |
| [NAS](#nas) | A model with a Docker-compatible container package |
| [Raspberry Pi](#raspberry-pi) | A ready-made SD card image, or a Pi with a 64-bit OS |

Without Docker, a Debian package runs gbs-anywhere as a service on a
Raspberry Pi or Linux PC; see [Without Docker](#without-docker).

The published image supports **Linux amd64 and arm64**. Docker Desktop runs
the Linux image on Windows and macOS. A NAS must support one of those two
architectures; the image does not support 32-bit ARM.

No computer that stays on? Get a Pi, as above. If you like to tinker, there
is also experimental firmware for an E65/E80 GbS on an
[ESP32-S3 board](E65-and-E80-GbS#on-an-esp32-s3-instead-of-a-computer).

## Before you start

![Your phone opens gbs-anywhere on port 80. An E64 WS connects to gbs-anywhere on port 80. gbs-anywhere connects to an E65/E80 GbS on port 30001.](https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/how-it-connects.svg)

- Put the host (the PC, server, NAS or Pi), grinder and phone on the same
  home network. A guest WiFi network may prevent them reaching one another.
  With VLANs, allow the connections in the picture.
- Tell your router to always give the host the same address, for example
  `192.168.1.20`. Routers call this "DHCP reservation", "address
  reservation" or "fixed IP". Do the same for an E65/E80 grinder. When an
  address changes, the link breaks until you enter the new one.
- **For an E64 WS, host port 80 must be free.** The grinder connects to that
  port. Allow access to it from your home network in the host's firewall.
- For an E65/E80 GbS, the app can use another host port if needed; see
  [Port 80 is already in use](#port-80-is-already-in-use).
- Keep the Docker volume mounted at `/data`. It holds your settings,
  integrations, shot history and E65/E80 pairing across container restarts
  and replacements.

Use the host's **home-network address** on your phone and grinder, not
`localhost` or a container's address. The app has no login: don't forward a
router port to it. To open it by another name, see
[Tailscale or a reverse proxy](#tailscale-or-a-reverse-proxy).

## Which version

This wiki follows the latest release, **0.5.0**. Choose an image before
you start:

| Image tag | What it contains |
|---|---|
| `latest` (or no tag) | The newest release, currently **0.5.0**: the E64 WS and the E65/E80 GbS. |
| A release number, such as `0.5.0` or `0.5` | Keeps a specific release (or its newest patch) until you choose another version. |
| `nightly` | Built from `main` each night when it changes. May differ from this wiki. |

**The examples below use the image without a tag**, which is `latest`. To
pin a version, add it, as in `ghcr.io/skamba/gbs-anywhere:0.5`.
See the [changelog](https://github.com/Skamba/gbs-anywhere/blob/main/CHANGELOG.md)
for changes between versions. The app shows its version under **Status**
and, while the [update check](App-guide#turn-the-update-check-on-or-off) is
on, says when a newer release is out.

Already running 0.2.1 or earlier? See
[Upgrading from 0.2.x](Upgrading-from-0.2.x) for what changes and how to go
back. From 0.3.x or 0.4.0, update as below: your setup, pairing and history
are kept. Updating is recommended, as 0.5.0 also has security updates. Good
to know:

- For scripts: since 0.5.0, the history in the API gives an E65/E80 grind that a newer one
  replaced as `discarded` instead of `aborted`.
- If you go back to an older release, it leaves **Discarded** shots out of the
  history and saves it without them.
- From 0.3.x, the E65/E80 pairing state in the API and the
  `--finishing-hold-s` and `--shot-window-s` flags changed too; see the
  changelog under 0.4.0.

## Desktop PC

Example: a Windows PC or Mac that is switched on while you make coffee.

1. Install and start **Docker Desktop** using Docker's instructions for
   [Windows](https://docs.docker.com/desktop/setup/install/windows-install/)
   or [macOS](https://docs.docker.com/desktop/setup/install/mac-install/).
   On Windows, use **Linux containers**. For a Linux desktop, use
   [Docker Engine](https://docs.docker.com/engine/install/) and the
   [server instructions](#server) below.
2. Open PowerShell on Windows, or Terminal on macOS. Run this as **one line**:

   ```sh
   docker run -d --name gbs-anywhere --restart unless-stopped -p 80:80 -v gbs-anywhere:/data ghcr.io/skamba/gbs-anywhere
   ```

3. On that computer, open `http://localhost/`. Then try
   `http://192.168.1.20/` on your phone, replacing the example with the
   computer's home-network address.
4. Keep the computer awake and Docker Desktop running while you brew.
   Docker Desktop's **Settings → General → Start Docker Desktop when you
   sign in to your computer** can start it after login; see Docker's
   [startup settings](https://docs.docker.com/desktop/settings-and-maintenance/settings/).
   The container's restart policy takes effect when Docker is running.

Continue with [Connect your grinder](#connect-your-grinder). A container
cannot answer the grinder while the computer is asleep or shut down.

## Server

Example: an always-on Linux server or mini PC on your home network.

1. Install **Docker Engine and the Compose plugin** using Docker's guide
   for [Ubuntu](https://docs.docker.com/engine/install/ubuntu/) or
   [Debian](https://docs.docker.com/engine/install/debian/), or choose your
   distribution from the [supported platforms](https://docs.docker.com/engine/install/).
2. Create a directory for the project, such as `gbs-anywhere`. Save the
   [Compose file below](#compose-file) there as `compose.yaml`.
3. In that directory, run:

   ```sh
   sudo docker compose up -d
   sudo docker compose ps
   ```

   If your account already has access to Docker, you can omit `sudo`.

4. Open `http://192.168.1.20/` on your phone, using the server's address.
   Then [connect your grinder](#connect-your-grinder).

Docker must start on boot for the container to come back after a restart.
The `unless-stopped` policy restarts it with Docker unless you deliberately
stopped it.

### Compose file

Use this file for a server, NAS project or Pi:

```yaml
services:
  gbs-anywhere:
    image: ghcr.io/skamba/gbs-anywhere
    container_name: gbs-anywhere
    restart: unless-stopped
    ports:
      - "80:80"
    volumes:
      - gbs-anywhere:/data

volumes:
  gbs-anywhere:
    name: gbs-anywhere
```

The first port number is the **host port**; the second is the container's
port. The named volume `gbs-anywhere` persists separately from the
container. This also uses the same volume name as the desktop command.
Run only one of these setups on a host at a time.

## NAS

Example: a Synology or QNAP NAS that supports Linux Docker containers.
Check your model supports **amd64 or arm64** and that its container package
is available. A NAS without that package cannot use this setup.

**Check port 80 first.** A NAS web service may already use it. If it cannot
be made available, use [another port](#port-80-is-already-in-use) for an
E65/E80 GbS, or another host for an E64 WS. An alternate app port alone does
not let the E64 WS connect.

### Synology

1. Install **Container Manager** from Package Center, if your model offers it.
2. Open **Container Manager → Project → Create**.
3. Name the project `gbs-anywhere` and select a project folder on the NAS.
4. Use the YAML editor or upload a `docker-compose.yml` containing the
   [Compose file](#compose-file). This maps host port 80 to container port 80
   and mounts the named volume at `/data`.
5. Finish the wizard and start the project. Use the published port directly;
   this setup does not need a Web Station portal.
6. Open `http://192.168.1.20/` on your phone, using the NAS address, then
   [connect your grinder](#connect-your-grinder).

Synology's [Project guide](https://kb.synology.com/en-global/DSM/help/ContainerManager/docker_project)
explains the project editor and controls. Keep the project's data volume
when updating or recreating it.

### QNAP

1. Install **Container Station** from App Center, if your model supports it.
2. Open **Container Station → Applications → Create**.
3. Name the application `gbs-anywhere` and paste the
   [Compose file](#compose-file) into its YAML editor.
4. Create and start the application.
5. Open the NAS address on your phone, then
   [connect your grinder](#connect-your-grinder).

See QNAP's [Container Station 3 guide](https://www.qnap.com/en-us/how-to/tutorial/article/how-to-use-container-station-3)
for the application wizard; names may differ on other versions.

## Raspberry Pi

Example: a Pi left on near your coffee setup. Use a suitable power supply
and storage for the Pi.

### The ready-made SD card (easiest)

[gbs-anywhere-pi](https://github.com/Skamba/gbs-anywhere-pi) is an SD card
image with gbs-anywhere already installed. You need a Raspberry Pi (3, 4, 5,
400, 500 or Zero 2 W), its power supply, a microSD card of 8 GB or more, and
a computer to write the card once.

1. Write the card with Raspberry Pi Imager, as described under
   [Flash the card](https://github.com/Skamba/gbs-anywhere-pi#flash-the-card).
   Enter your WiFi there, and `gbs-anywhere` as the hostname.
2. Put the card in the Pi, plug in the power and give it a few minutes.
3. On your phone, open **http://gbs-anywhere.local/**. If that doesn't open,
   look for `gbs-anywhere` in your router's list of devices and open its
   address, such as `http://192.168.1.20/`.
4. [Connect your grinder](#connect-your-grinder).

### Set up the Pi yourself

Use **Raspberry Pi OS Lite (64-bit)**, with Docker as below (on a Pi 4 or
Pi 5) or the [Debian package](#without-docker) instead:

1. Use [Raspberry Pi Imager](https://www.raspberrypi.com/software/) to
   install the **64-bit** OS. Configure your network and, if you want to
   manage it from another computer, SSH. Raspberry Pi's
   [getting-started guide](https://www.raspberrypi.com/documentation/computers/getting-started.html)
   covers the first boot.
2. Connect the Pi to the same network as the grinder and give it a fixed
   address in your router, for example `192.168.1.20`.
3. Install Docker Engine and the Compose plugin using Docker's
   [Debian instructions](https://docs.docker.com/engine/install/debian/).
   Docker directs **64-bit Raspberry Pi OS** users to that guide. This
   image does not run on a 32-bit Pi OS installation. On Raspberry Pi OS,
   `dpkg --print-architecture` should report `arm64`.
4. On the Pi, save the [Compose file](#compose-file) as `compose.yaml` in a
   project directory. In that directory, run:

   ```sh
   sudo docker compose up -d
   sudo docker compose ps
   ```

   Docker selects the `arm64` image automatically; no platform override is
   needed on a 64-bit Pi OS.

5. Open `http://192.168.1.20/` on your phone, using the Pi's address, then
   [connect your grinder](#connect-your-grinder).

## Without Docker

On a Raspberry Pi with 64-bit Raspberry Pi OS (Pi 3, 4, 5, Zero 2 W),
Debian 12 or newer, or Ubuntu 24.04 or newer, you can install the Debian
package instead of Docker:

1. Download it from the
   [latest release](https://github.com/Skamba/gbs-anywhere/releases/latest):
   `arm64` for a Raspberry Pi, `amd64` for a PC.
2. In the folder you downloaded it to, run (with the version and
   architecture of the file):

   ```sh
   sudo apt install ./gbs-anywhere_0.5.0-1_arm64.deb
   ```

3. Open `http://192.168.1.20/` on your phone, using the computer's address,
   then [connect your grinder](#connect-your-grinder).

This runs gbs-anywhere as the `gbs-anywhere` service on port 80 and starts
it at boot. What you set up in the app, the shot history and the E65/E80
pairing are kept in `/var/lib/gbs-anywhere`. Start settings such as
`GRINDER_HOST`, and extra flags in `GBS_ANYWHERE_ARGS` (say
`GBS_ANYWHERE_ARGS=-p 8080`), go in `/etc/default/gbs-anywhere`; run
`sudo systemctl restart gbs-anywhere` after changing it.
`journalctl -u gbs-anywhere` shows the log.

To update, install the newer package the same way.
`sudo apt remove gbs-anywhere` keeps your data, and
`sudo apt purge gbs-anywhere` deletes it as well.

## Connect your grinder

If the page opens and says **No grinder connected**, installation is done;
the grinder still needs setup. Tap **Set up grinder ›** under System status
on the Start tab: it asks which grinder you have and takes you through its
steps.

- **[E64 WS](E64-WS):** enter the host's address in the grinder's Xenia
  configuration. The setup shows the address to enter.
- **[E65/E80 GbS](E65-and-E80-GbS):** enter the grinder's own address in the
  setup, then pair on the grinder. The host needs to reach the grinder on
  HTTPS port 30001.

Next, use the [App guide](App-guide) to enter a shot by hand. Integrations
are optional: [La Marzocco cloud](La-Marzocco-cloud) and
[Half Decent Scale](Half-Decent-Scale) can report the numbers for you.

## Update an installation

**Back up your data first**, while the container still exists. This copies it
to a folder where you run it:

```sh
docker cp gbs-anywhere:/data ./gbs-anywhere-backup
```

Where Docker needs `sudo`, use it here too. The backup includes passwords as
well as settings and history, so keep it private.

For a Compose installation, run these in the directory with `compose.yaml`
(omit `sudo` when it is not needed):

```sh
sudo docker compose pull
sudo docker compose up -d
```

For an installation made with `docker run`, use these commands, then run
**your own `docker run` command** again (the default one is under
[Desktop PC](#desktop-pc)):

```sh
docker pull ghcr.io/skamba/gbs-anywhere
docker stop gbs-anywhere
docker rm gbs-anywhere
```

Your data stays in the volume, as long as the command mounts it at `/data`
again. The app shows the new version under **Status**. On a NAS, use the container package's
image-update and recreate controls with the existing project and volume.

Do not delete the volume or use `docker compose down -v` when you want to
keep your setup.

## Tailscale or a reverse proxy

The app opens by the host's IP address and by home-network names such as
`gbs-anywhere.local`. Any other name must be allowed in full, for example
`gbs.tail1234.ts.net`:

- Compose: under the service, add

  ```yaml
      environment:
        ALLOW_HOST: gbs.tail1234.ts.net
  ```

- `docker run`: [replace the container](#update-an-installation), with
  `-e ALLOW_HOST=gbs.tail1234.ts.net` before the image name in your command.
- Debian package: `ALLOW_HOST=gbs.tail1234.ts.net` in
  `/etc/default/gbs-anywhere`.

A reverse proxy must pass the `Host` header through. The app has no login, so
don't open it to the internet.

## If it doesn't work

Once the app opens, look at **System status** on Start and at the
[Log](App-guide#open-the-log) at the bottom of Status first: most problems
are spelled out there.

### Port 80 is already in use

Docker may report that the port is already allocated or cannot be bound.
Another web service or container on the host may be using it.

- **E64 WS:** make host port 80 available or use another host. The grinder
  uses port 80; changing only the Docker host port to 8089 does not work.
- **E65/E80 GbS:** you can publish the app on 8089 instead. In Compose,
  replace `"80:80"` with `"8089:80"`; in the desktop command, replace
  `-p 80:80` with `-p 8089:80`; for the Debian package, set
  `GBS_ANYWHERE_ARGS=-p 8089` in `/etc/default/gbs-anywhere`. Open `http://192.168.1.20:8089/` on your
  phone, using your host's address. The grinder connection still uses
  port 30001.

### The app opens on the host but not on your phone

Use the host's home-network address, with the chosen port. Check that the
host and phone are on the same network, that WiFi client isolation is off
for that network, and that the host's firewall allows the published port
from your home network. Keep Docker Desktop and the host awake.

### The container is not running

With Compose, run `sudo docker compose ps -a` and
`sudo docker compose logs --tail 50`. For the desktop command, use
`docker ps -a` and `docker logs --tail 50 gbs-anywhere`.
On a NAS, open the container's logs in its container package. For the
Debian package, use `systemctl status gbs-anywhere` and
`journalctl -u gbs-anywhere -n 50`.

If Docker reports **no matching manifest**, check the host uses amd64 or
arm64 Linux containers. On a Pi, use a 64-bit OS; on Windows, switch Docker
Desktop to Linux containers.

### Settings disappear after replacing the container

Mount the **same named volume** at `/data` every time. The examples use a
volume called `gbs-anywhere`. Without it, a new container has no saved
settings or pairing. Keep the same volume when recreating a NAS project.

### gbs-anywhere on a Mac cannot reach the grinder

This applies when gbs-anywhere runs from source in a terminal, not in
Docker, and the log shows "No route to host". macOS can deny local-network
access to programs that keep running in the background after the terminal
or SSH session ends. Run gbs-anywhere in Docker, or allow your terminal app
under **System Settings → Privacy & Security → Local Network**.

### The app opens but the grinder is not connected

Follow the troubleshooting on the [E64 WS](E64-WS#if-it-doesnt-work) or
[E65/E80 GbS](E65-and-E80-GbS#if-shots-dont-arrive) page.

### Still stuck

Copy the log (**Status → Log → Copy the last 60 minutes**; see
[Open the log](App-guide#open-the-log)) and open an
[issue](https://github.com/Skamba/gbs-anywhere/issues). Say what you did,
what you expected and what happened, with the host type, grinder model, app
version and what the app shows.
