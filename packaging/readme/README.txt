USBscape {version}
================

USBscape shows what is plugged into your computer, what runs slower than
it could, and whether the port or the cable is to blame. It also tests
drives, cables, mice, keyboards, microphones and headphones, and shows
how your USB disks are doing.


First steps
-----------

1. Open USBscape. A short tour shows the most important places.
2. Look for orange on the map. It marks devices that are slower than they
   could be. Click one to read what to do.
3. Open "Tests" to measure a drive or a cable or to try your mouse,
   keyboard, microphone or headphones.

When you close the window, the program stays by the clock, on a Mac in
the menu bar. Click its icon there for a small panel with your devices.
To quit, right-click the icon and choose "Quit". GNOME shows the icon
only with the AppIndicator extension, which Ubuntu already has.


Good to know
------------

- Tests of drives write only their own temporary file and delete it
  afterwards. Still, keep a copy of files that matter to you.
- The fake drive check fills the free space of the drive. It can take
  hours on a large one.
- To read the condition of a disk (SMART) the system asks for an
  administrator's consent. Nothing on the disk changes. Sticks and
  memory cards keep no such record.
- Test tones can be loud. Start quietly, above all with headphones on.
- Recordings from the microphone test stay in memory and disappear when
  you leave the test.
- USBscape never connects to the internet. Settings, port names and
  history stay on this computer.


Update
------

Install the new version over the old one. Settings, port names and
history stay.


Remove
------

Windows:           Settings, Apps, USBscape, Uninstall
Debian, Ubuntu:    sudo apt remove usbscape
Fedora:            sudo dnf remove usbscape
Other Linux:       ./uninstall.sh in the folder with the program
macOS:             turn off "Start with the system" in Settings, then
                   move USBscape from Applications to the Trash

Your settings and history stay in this folder until you delete it:

Windows:           %LOCALAPPDATA%\USBscape
Linux:             ~/.local/share/USBscape
macOS:             ~/Library/Application Support/USBscape


Licence and source code
-----------------------

USBscape is free, open source software under the GNU General Public
License, version 3. The full text is in the file LICENSE. You may use,
share and change the program under its terms. It comes without any
warranty.

Source code, all versions and a place to report problems:
https://github.com/PiotrSmola/ProjektBezNazwy2

The Inter font is under the SIL Open Font License, see OFL.txt. The
licences of all other parts are in THIRD-PARTY.txt.
