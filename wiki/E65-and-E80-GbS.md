The E65W, E65T, E80W and E80T GbS grinders are set up the same way. They
don't poll a machine: over the grinder's **Local WiFi** (under **Machine To
Machine → GBS COFFEE MACHINES**), a machine pairs with the grinder and
answers its request after every Grind-by-Sync grind. gbs-anywhere does that
once it knows the grinder's address. It talks to the grinder on port 30001
over HTTPS.

Tested with the E65W GbS; the other models offer the same option. Needs
gbs-anywhere 0.3.0 or newer; 0.2.1 and earlier support the E64 WS only.

Install it first: see [Installation](Installation).

## Give gbs-anywhere the grinder's address

gbs-anywhere connects to the grinder, not the other way round: it needs the
grinder's address, and the grinder needs nothing from the computer.

The address is in the grinder's own WiFi settings under **Connectivity**,
or in your router's list of devices, e.g. `192.168.1.30`. Give the grinder
a DHCP reservation in your router so it keeps that address. If you also set
the address on the grinder, use the same one in both places.

The [setup](#pair-the-grinder) asks for the address in its first step.
You can also set it:

- on the grinder card under **Status**: its ⋮ menu → **Enter IP address**
  (**Change IP address** once one is set), or
- when starting gbs-anywhere: `-e GRINDER_HOST=192.168.1.30` before the
  image name in Docker, `GRINDER_HOST=192.168.1.30` in
  `/etc/default/gbs-anywhere` for the Debian package, or
  `--grinder 192.168.1.30` from source.

An address set in the app is saved and wins over `GRINDER_HOST` from then
on; its form says where the current one comes from. A new address takes
effect at once and keeps the pairing. Saving the field empty stops
gbs-anywhere from talking to the grinder.

## Pair the grinder

Before you start, on the grinder:

- Put it on the same network as the computer running gbs-anywhere.
- Under **Machine To Machine → GBS COFFEE MACHINES**, leave the other
  machines off.
- Set **Grouphead Selection** to **Grouphead 1** (or **All**). Grind-by-Sync
  only learns from shots of the selected group, and gbs-anywhere is a
  one-group machine.

Then open the app on your phone, keep the phone at the grinder, and tap
**Set up grinder ›** under System status on the Start tab. Choose
**E65 / E80**. (If the address is already set, System status says
**Grinder not set up**, or **Pairing** once the grinder shows a code: tap
**Set up grinder ›** there, or **Set up** on the grinder card under
Status.)

The setup has five steps and uses the grinder's own menu names:

1. **Connect the grinder.** Enter the grinder's IP address and tap
   **Connect**. The app says whether it found the grinder.
2. **Start pairing on the grinder.** From the main menu (the lower-left
   button on the home screen), open **Connectivity → Machine To Machine →
   GBS COFFEE MACHINES** and switch it on. The switch's name varies (just
   **Enable**, **… Generic WiFi** or **… gbs-anywhere**); the line below it
   says **Local WiFi connected**. Then open **Configuration** and tap
   **Start Pairing**. While pairing runs, the grinder shows **Stop
   Pairing** and **In progress**; if it shows **Timeout**, tap **Start
   Pairing** again.
3. **Accept device "gbs-anywhere".** Within a few seconds **gbs-anywhere**
   shows up under **AVAILABLE DEVICES**, and the app shows its **Pairing
   Code**. If the codes match, tap **Accept Pairing** on the grinder, then
   **Accepted** in the app. If gbs-anywhere is listed more than once, accept
   the entry with the app's code; it may be further down. If the codes
   don't match, don't accept: the next attempt brings a new code.
4. **Grinder restarts.** Don't touch the grinder now. Its pairing may show
   **Timeout**, its screen freezes and the LED pulses red, then white while
   it restarts and reconnects. This usually takes about 4 minutes. The app
   shows how long it has waited and goes on by itself; keep the page open.
5. **Confirm the pairing.** On the grinder, open **Configuration**: once
   paired, it shows the **Pairing ID**. Enter it in the app and tap
   **Confirm this Pairing ID**. gbs-anywhere checks it with the grinder.

Last, the app asks you to tap the back arrow on the grinder and check that
**Status** under GBS COFFEE MACHINES says **On**. If it doesn't, the setup
starts again at step 2.

The setup follows what gbs-anywhere sees and what you answered, so a
reload, or a phone that slept, picks up where you were.

The first part, from choosing the grinder to the restart:

<img src="https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/grinder-setup.webp" width="390" alt="Choose E65 / E80, enter the grinder's IP address, enable Local WiFi and start pairing on the grinder, compare the Pairing Code, accept on the grinder and tap Accepted; the grinder then restarts.">

[View a still image](https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/grinder-setup.png).

The second part, from the restart to the end (the wait is shortened):

<img src="https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/grinder-setup-confirm.webp" width="390" alt="Leave the grinder alone while it restarts and the timer counts down, enter the Pairing ID the grinder shows, confirm that Status says On, and see Setup complete.">

[View a still image](https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/grinder-setup-confirm.png).

![Pairing checklist: enable Local WiFi and select Grouphead 1, enter the grinder address in the setup, start pairing on the grinder, match the code, accept pairing, and confirm the Pairing ID.](https://raw.githubusercontent.com/wiki/Skamba/gbs-anywhere/images/e65-pairing.svg)

*Pairing checklist; the code shown by your own app is the one to match on
your grinder. This is a diagram, not a recording of the grinder display.*

The pairing is saved next to the settings file (`grinder-pairing.json` in
`/data` for Docker, `/var/lib/gbs-anywhere` for the Debian package), so a
restart needs no new pairing, and neither does a new address for the
grinder. The grinder card under Status shows the **Pairing ID**. To pair
again, **Clear pairing** in its ⋮ menu opens the setup, which starts by
clearing the pairing on the grinder.

## Make a recipe use Grind-by-Sync

Turn on **Enable GbS** in the recipe and set **Brew Time** (target time),
**Brew Weight** (target weight in the cup) and **GbS start DD** (the grind
setting to start from).

Two more settings on the grinder are worth a look:

- **GbS Brew Time Tolerance** (on the E65W under **Settings**: Off, Small,
  Medium or Large): how close to the target time a shot must be for the
  grinder to count it as correct.
- **Disc Distance lower limit**, if your grinder offers it: the finest
  setting the grinder may choose. A limit just below your usual setting
  keeps one odd shot from making the next one choke. Change it when you
  change beans.

## Pull a shot

There is no knob press: the Grind-by-Sync grind itself tells gbs-anywhere a
shot is coming.

1. Open `http://<computer's IP>/` on your phone.
2. Grind with a GbS recipe. The app notices the grind by itself and starts
   its timer.
3. Pull the shot. Time it from pump start (always use the same timer),
   weigh the cup, and enter both in the app. Tap **Send**. Or let an
   [integration](App-guide#add-an-optional-integration) report it.
4. The grinder adjusts its grind setting for the next shot.

The [shot-entry animation](App-guide#send-a-shot) shows the same time, weight and
**Send** controls. It uses an E64 WS: skip its knob-press step on the
E65/E80 GbS. Your app timer starts after the grind instead.

Things to know:

- **The shot window.** The grinder waits for the shot for up to 3 minutes
  after the grind, unless changed under **Status → Settings → Time to pull
  the shot** (or with `--shot-window-s`). After that gbs-anywhere tells the
  grinder the shot was cancelled.
- **Grinding again first** cancels the shot the grinder was waiting for: the
  newer grind is the next shot.
- **The grinder only learns from a shot over 10 s and within 15 s of the
  recipe's Brew Time** (for 28 s: over 13 s, up to 43 s; for 20 s: over
  10 s, up to 35 s), and not from an aborted shot. Leaving the weight empty
  sends the recipe weight.
- **A short WiFi drop loses no shot.** A shot that cannot reach the grinder
  right away is retried for two minutes.
- The **History** tab keeps the last 200 shots, with time, weight, target and
  how each one ended.

## If pairing doesn't work

The setup handles most of this by itself and says what to do next. In
short:

**The grinder restarts right after you accept.** That is normal: the screen
freezes and the LED pulses red, then white. Leave the grinder and
gbs-anywhere alone. gbs-anywhere checks the pairing 30 s after you tap
**Accepted** and sends the grinder nothing until then. When that check goes
unanswered, it sends nothing for 3 minutes, because a request while the
grinder starts up can make it lose the new pairing. Then it checks again.
The setup waits with you and counts down. Then open **Configuration** on
the grinder:

- **A Pairing ID next to gbs-anywhere:** the pairing is made. Enter that
  number in step 5 of the setup. The ID is also under **Diagnosis**, after
  the serial number. `GRINDER_PAIRING_ID` (`--grinder-pairing-id`) sets it
  from the command line, unchecked.
- **No Pairing ID:** the pairing wasn't kept, and it can't be brought back.
  The setup says so and asks you to restart the grinder before the next
  try: switch it off, wait 20 seconds, switch it on and wait until it is
  back on the WiFi. That also clears the grinder's list of pairing
  requests, so only the new one shows. The setup then starts again at step
  2 with a new Pairing Code. **Enable** under GBS COFFEE MACHINES may be
  off again after the restart: switch it on first.

Pairing sometimes takes several tries. It seems to stick more easily on an
idle grinder: don't grind right before or while you pair, and leave the
grinder alone after you accept until it has fully started again. Once a
pairing sticks, avoid **Clear Pairing**, as it means pairing anew.

Lost every time? Copy the lines around the accept from the log (**Log ›**
in System status opens it; Copy replaces IP addresses) and open an issue
with them; see [Still stuck](Installation#still-stuck).

**You didn't tap Accepted in the app.** gbs-anywhere then checks the
pairing every 40 s, and the setup keeps waiting for the tap. If the grinder
hadn't accepted by the check, the setup says so: tap **Accept Pairing** on
the grinder, then **Accepted** in the app again.

**gbs-anywhere never shows up under AVAILABLE DEVICES, or the app shows no
Pairing Code.**

- Check that the app found the grinder in step 1. If it says it can't
  reach the grinder, check the address and that the grinder is on.
- Check that **Local WiFi connected** is switched on under GBS COFFEE
  MACHINES, then tap **Start Pairing** again.
- The computer and grinder must be on the same network. Guest networks and
  separated VLANs block the connection on port 30001.
- If the grinder shows **Timeout** next to Start Pairing, its pairing search
  ended: tap **Start Pairing** again.
- A grinder that doesn't answer is tried again at least every 10 s while it
  isn't paired, so the code follows soon after it answers again.

**System status says "Grinder not set up" although the setup was done.** The
grinder answers but turns the pairing down, as a grinder not set up for
pairing does. Check **Local WiFi connected** under GBS COFFEE MACHINES,
then run the setup again. Any
other error while not paired shows as an error, with its detail and the
way to the log.

**The grinder has no "Xenia" option.** That option is the E64 WS's. Use
**Local WiFi** under **GBS COFFEE MACHINES**, as above.

**The grinder's Diagnosis shows the activity status as off, or group 1 as
unknown.** gbs-anywhere is not reaching the grinder. Check that it runs
(the app opens), that the grinder address on the grinder card under Status
is right, and the log for "not reachable".

**Start over.** Tap **Clear pairing** in the grinder card's ⋮ menu under
Status. The setup opens and takes you through clearing the pairing on the
grinder (**Configuration → Clear Pairing**, at the very bottom) and pairing
again. Clear Pairing can switch Local WiFi off on the grinder: switch it on
again when the setup asks.

## If shots don't arrive

**The app says "The grinder does not answer".** The grinder is off, in
standby (for example on a schedule or a smart plug) or gone from the
network. A grinder that doesn't answer within 15 s counts as not
connected. Nothing to do: gbs-anywhere reconnects by itself as soon as it
can reach it. The log says once that the grinder is not reachable, and
again when it is back. If the grinder is on and the app still says so,
check the address on the grinder card under **Status**. If the grinder got
a new IP address, enter it with **Change IP address** in the card's ⋮ menu;
the pairing is kept. Give the grinder a DHCP reservation so it does not
happen again.

**The app says "The grinder answers, but the connection is not working
right now", or System status is orange with "Grinder problem".** The
grinder is reachable but refuses or does not understand the requests. When
System status is orange, only the last request failed, and shots can still
be made; the grinder card shows **Problem** and what went wrong. The last
error is shown below the message; **Log ›** next to it opens the details.
gbs-anywhere keeps trying. If it does not clear up within a few minutes,
restart the grinder. If that does not help either, see
[Still stuck](Installation#still-stuck).

**The app says the grinder "no longer knows this gbs-anywhere".** The
pairing was cleared on the grinder, which can also switch Local WiFi off.
Pair again, as in **Start over** above.

**The grind does not start a shot in the app.** Check that the recipe uses
GbS, that gbs-anywhere is the only machine enabled under GBS COFFEE
MACHINES, and that **Grouphead Selection** is **Grouphead 1** or **All**.

**"Timeout: no shot within …".** The numbers came after the shot window, so
the grinder was told to skip the shot. Raise **Time to pull the shot** under
Status → Settings if you need longer. With an integration, the window also
has to cover the few seconds it needs to report.

## If the grinder doesn't adjust as expected

**The shot was reported, but the grinder did not change its setting.**

- Is **Grouphead Selection** on the grinder **Grouphead 1** or **All**?
- Is GbS on in the recipe (**Enable GbS**)?
- Was the shot close to the target? The grinder may count it as correct
  (**GbS Brew Time Tolerance**) and change little or nothing.
- Was the shot within 15 s of the recipe's **Brew Time**, and over 10 s?
  The grinder ignores other shots, as well as aborted and cancelled ones.
  The History tab shows how each shot ended, and the log shows
  "grinder: sent …" for every shot that reached the grinder.

**The grinder adjusts too much: one shot is too fast, the next one
chokes.** GbS can change the setting noticeably after a single shot, and the
change only shows fully once the coffee left inside the grinder is used up,
often after two or three doses.

- Set the **Disc Distance lower limit** just below your usual setting, so a
  jump can never go far enough to choke the shot.
- Try a **GbS Brew Time Tolerance** (for example **Medium**), so the grinder
  counts shots close to the target as correct.
- Avoid changing the grind setting by hand while GbS learns. If you do,
  purge a little coffee afterwards, so the next shot is ground at the new
  setting.
- Judge a change after one or two shots, not on the first.

## On an ESP32-S3 instead of a computer

[gbs-anywhere-esp32](https://github.com/zpmdd/gbs-anywhere-esp32) is a
separate, experimental firmware that does the same job on an ESP32-S3
board, with shots reported by La Marzocco cloud. You pair the grinder with
gbs-anywhere once, then move the pairing to the board. It is a community
project and not part of this repository; please report its issues there.
