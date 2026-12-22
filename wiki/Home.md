## What it does

Grind-by-Sync grinders set their grind by themselves from each shot's time and
weight, which only a few connected espresso machines can report. gbs-anywhere
takes that machine's place, so you can use your own:

![A loop of four steps: 1. Grind with a GbS recipe. 2. Pull the shot, time it and weigh it. 3. Send both on your phone. 4. The grinder adjusts for the next shot.](https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/shot-loop.svg)

An integration can report the time and weight for you. gbs-anywhere works with the E64 WS and the E65/E80 GbS
(E65W, E65T, E80W, E80T).

## Get started

1. [Install gbs-anywhere](Installation) on a Raspberry Pi, PC, server or NAS.
2. Connect your grinder: tap **Set up grinder ›** in the app, which takes you
   through it. The [E64 WS](E64-WS) and [E65/E80 GbS](E65-and-E80-GbS) pages
   have the details and troubleshooting.
3. [Use the app](App-guide): report shots, change settings and review history.

## Optional integrations

- [La Marzocco cloud](La-Marzocco-cloud)
- [Half Decent Scale](Half-Decent-Scale)

## Reference and help

- [Versions and updates](Installation#which-version)
- [Upgrading from 0.2.x](Upgrading-from-0.2.x)
- [Installation troubleshooting](Installation#if-it-doesnt-work)
- [Options and API](https://github.com/Skamba/gbs-anywhere#options)
- [Changelog](https://github.com/Skamba/gbs-anywhere/blob/main/CHANGELOG.md)
- [Report a problem](https://github.com/Skamba/gbs-anywhere/issues)
