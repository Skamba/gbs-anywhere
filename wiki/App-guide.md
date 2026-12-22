The Start, Status and History tabs put everyday controls on your phone.
Open `http://<computer's IP>/` on the same network as gbs-anywhere, for
example `http://192.168.1.20/`, and add it to your home screen.

This guide and its recordings follow the latest release, 0.4.0. They show
the real app at a phone viewport of **390 × 844 px**, captured at **2×**
resolution. The animations use lossless WebP, displayed at 390 px wide;
the PNG stills are also captured at 2×. Captions sit below the app, and a
green indicator shows each tap. Grinder traffic and shot readings are
simulated. No real account or device details are used. Each animation loops
and has a still image link; the written steps contain the same instructions.

Set up your grinder first: tap **Set up grinder ›** on the Start tab (see
[Set up the grinder](#set-up-the-grinder)), or follow the
[E64 WS](E64-WS) or [E65/E80 GbS](E65-and-E80-GbS) page. Typing a shot by
hand needs no integration.

## Send a shot

1. Grind with a GbS recipe. On an E64 WS, press the grinder's rotary knob
   and start the shot on the machine right away. An E65/E80 GbS starts
   waiting after the grind, with no knob press.
2. Time from pump start, weigh the coffee in the cup, and enter your
   measured **Shot time** and **Weight** on Start.
3. Tap **Send**. Step 3 opens and stays open with the shot, the grinder's
   rating and what to expect next. The grinder adjusts for the next shot.

<img src="https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/enter-shot.webp" width="390" alt="Enter a measured shot time and cup weight, tap Send, and see the result in step 3, which opens by itself.">

[View a still image](https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/enter-shot.png).

The recording shows an E64 WS and uses **28 s / 36 g** as an example.
The large app timer is time since the knob press or grind; enter the
shot time you actually measured. Leaving Weight empty uses the recipe
weight; a weight you typed stays for the next shot. The grinder ignores
shots of 10 s or less, and also those over 80 s on an E64 WS, or more than
15 s off the target time on an E65/E80 GbS.

The step that is running, or the one that failed, opens by itself. A
closed step shows what it came to under its title: the recipe target, the
shot, or the rating with its trend. Step 2
also shows how much of the shot window is left. With an integration the
shot is reported by itself. If it has not arrived a minute after the shot
should have ended (sooner with a short shot window), or the integration is
not working, the app says so and shows the fields to type it in.

## Read the result

With a target time, as an E65/E80 GbS sends it, step 3 says whether the
shot was too fast, too slow or on target, and what to expect next time.
That is a guess: the grinder decides by itself, and may count a shot near
the target as correct. On an E64 WS, which sends no target time, step 3
says the shot went to the grinder.

After the grinder changes its setting, the next shot or two may still
contain coffee ground at the old setting, as some stays inside the grinder.
Judge the change after that, not on the very next cup. If the grinder
adjusts too much or not at all, see the troubleshooting for the
[E64 WS](E64-WS#if-it-doesnt-work) or the
[E65/E80 GbS](E65-and-E80-GbS#if-the-grinder-doesnt-adjust-as-expected).

## Abort a shot

1. While the app waits for a shot, tap **Abort shot**.
2. In the confirmation, tap **Abort shot** again.
3. The grinder skips this shot and keeps its grind setting. Grind again
   when you are ready for the next one.

<img src="https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/abort-shot.webp" width="390" alt="Tap Abort shot, confirm the action, and see the shot marked aborted.">

[View a still image](https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/abort-shot.png).

## Check System status

**System status** at the top of Start says whether everything is ready;
tap it for the details.

- When something keeps a shot from starting, such as **No grinder
  connected**, it opens by itself and says why in plain words. Step 1 then
  shows **Blocked**.
- When shots still work but something needs a look, such as an integration
  that is not working, it turns orange and says so.
- The last error, if there is one, sits in a box with **Log ›**, which
  opens the [log](#open-the-log).

## Review shot history

1. Open **History** to see recent shots, newest first, with time, weight
   and outcome. Recipe targets appear when available, and the integration
   that reported a shot is named next to the target.
2. Tap an outcome chip to hide that kind of shot; tap it again to show it.
   Filtering does not delete shots.

<img src="https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/history.webp" width="390" alt="Open History and toggle the Aborted filter to hide and show aborted shots.">

[View a still image](https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/history.png).

History lists each shot the grinder asked for, grouped by day. Each one
ended as:

- **Success**: the time and weight were reported. A shot the grinder
  ignores (see [Send a shot](#send-a-shot)) shows **Ignored**.
- **Aborted**: by you, replaced by a newer grind, or the grinder address
  changed.
- **Error**: for example, no shot within the shot window.

The last 200 shots are kept. With a settings file (the Docker image has
one in `/data`), history is kept across restarts.

## Check the Status tab

Status has one card for each part of gbs-anywhere:

- **Grinder**: its state, address, Pairing ID on an E65/E80 GbS, the last
  contact and what it is doing. **Set up** opens the
  [setup](#set-up-the-grinder) while the grinder isn't set up. Its ⋮ menu
  has **Change IP address** (**Enter IP address** while none is set) and,
  while an E65/E80 is paired, **Clear pairing**.
- **Machine integrations**: each one with its state and last shot. The ⋮
  menu has **Edit**, and **Delete** for those added in the app.
- **Settings**: Time to pull the shot and Update check, like the grinder's
  IP address, are saved on the computer running gbs-anywhere and kept after
  a restart.
  From then on they win over the matching start setting (flag or
  environment variable). Appearance and Language are kept on each phone or
  computer.
- **gbs-anywhere**: the installed version and, with the
  [update check](#turn-the-update-check-on-or-off) on, whether a newer one
  is out, with a link to what's new.
- **Log**: closed until you tap it; see [Open the log](#open-the-log).

## Change the shot window

1. Open **Status → Settings → Time to pull the shot**.
2. Use **− / +** to change it by 15 seconds (a minute above 10:00), or tap
   the value and type a time such as **4:00**, **2.5** (minutes), **150**
   (seconds) or **150 s**. A whole number is minutes up to 60 and seconds
   above; **0** is no limit. Press Enter or leave the field to save.
3. The new window takes effect immediately, including for an open shot.

<img src="https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/shot-window.webp" width="390" alt="Open Status, increase the shot window by 15 seconds, type 4:00, and press Enter to save.">

[View a still image](https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/shot-window.png).

The default is 3 minutes; the app offers 0:30 to 60:00, or **No limit**.
It is the time
allowed after the knob press (E64 WS) or grind (E65/E80) for the shot to
be reported. A timeout tells the grinder to skip it. With a settings file,
changes survive a restart and take precedence over the startup flag.

The window runs until the numbers arrive, so allow for tamping, the shot
itself and, with an integration, the few seconds it takes to report.

## Change appearance

Under **Status → Settings → Appearance**, choose **System**, **Light** or
**Dark**. System follows your device. This choice stays on this device;
it does not change the appearance on someone else's phone.

<img src="https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/appearance.webp" width="390" alt="Switch from System to Dark, then Light, and back to System in Appearance.">

[View a still image](https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/appearance.png).

[See the dark appearance](https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/appearance-dark.png).

## Change the language

Under **Status → Settings → Language**, choose **Auto** (the device's
language), **English** or **Deutsch**. Like the appearance, this choice
stays on this device. Error messages, log lines and the texts of an
integration the app has no wording for stay in English.

## Turn the update check on or off

Under **Status → Settings → Update check**, choose **On** or **Off**. While
it is on, gbs-anywhere asks GitHub a minute after it starts, and then once
a day, whether a newer release is out; the gbs-anywhere card under Status
says so. GitHub sees the request like any other, including your IP
address; it carries nothing but the gbs-anywhere version. The startup
flag is `--update-check off` (`-e UPDATE_CHECK=off` in Docker); a choice
made in the app wins.

## Set up the grinder

Tap **Set up grinder ›** under System status on the Start tab (or **Set
up** on the grinder card under Status). While no grinder is known yet, the
setup first asks which one you have. It then takes you through the steps
in the grinder's own menu names, and a reload keeps your answers.

- **E64 WS:** enable Xenia, enter the address the app shows on the grinder,
  and wait until the grinder polls. See [E64 WS](E64-WS#connect-the-grinder).
- **E65/E80 GbS:** enter the grinder's address, start pairing on the
  grinder, compare the Pairing Code and accept, wait while the grinder
  restarts, and confirm the Pairing ID. See
  [Pair the grinder](E65-and-E80-GbS#pair-the-grinder).

To change an E65/E80's address later, tap **Change IP address** in the
grinder card's ⋮ menu under **Status**, enter it and tap **Save**; the
pairing is kept. The form says where the current address comes from, and **Use start
setting** goes back to `GRINDER_HOST` when that is set. For an **E64 WS**,
leave the address empty: the grinder needs gbs-anywhere's address instead.

## Add an optional integration

Under **Status → Machine integrations**, tap **+** and choose:

- [La Marzocco cloud](La-Marzocco-cloud#open-and-fill-in-the-setup-form) for a connected machine's coffee log.
- [Half Decent Scale](Half-Decent-Scale#add-the-scale-on-your-phone) for time from first drops and weight over WiFi.

Each page has a setup animation. Those recordings stop before **Add** and use
example details. On your setup, add your own details and wait for the
integration card to say **Ready**. If an integration is not working, or has
not reported the shot a minute after it should have ended, the app shows
the fields to enter it yourself. Whichever report arrives first wins, also
when several integrations run at once.

To update an integration added in the app, open its card's ⋮ menu →
**Edit**, change the fields and tap **Save**. Leaving Password empty keeps
the saved password. **Delete** removes the integration and its saved
settings. An integration from startup flags shows "From the start
settings" and has no **Delete**: remove its flags to turn it off. With a
settings file (the Docker image has one), its **Edit** first offers to
**Move into the app**; read that confirmation before continuing. See
[Upgrading from 0.2.x](Upgrading-from-0.2.x#after-the-upgrade) for what
happens to the flags afterwards.

## Open the log

1. Open **Status**, scroll to **Log**, and tap its heading. Or tap
   **Log ›** next to the last error in System status.
2. Use **Warnings only** to narrow the list; tap it again to show all
   activity. **Follow** keeps new lines in view.
3. Use **Copy the last 60 minutes** (up to 500 lines, as filtered) or
   **Download the complete log** (a text file) when you need a copy. Both
   replace IP addresses with placeholders. Review the copy for other
   personal details before posting it in a public issue.

<img src="https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/view-log.webp" width="390" alt="Open Log on Status, review recent activity, toggle Warnings only, and restore all lines.">

[View a still image](https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/view-log.png).

The log holds the last 1,000 lines at INFO level and above. This recording
contains only local demo activity.

**Copy does nothing?** Browsers limit the clipboard on plain `http://`
pages. The app then shows the text so you can select and copy it by hand.
**Download** always works.
