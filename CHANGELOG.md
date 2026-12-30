# What's new in Tern Desktop

<!-- An entry can end with a "see:" note naming where its change shows on the desktop (settings PAGE, shell COMMAND, osk show or emoji, app updates or settings). Software Update's Changelog gives it a "See the change" button that opens that place. -->

Every change to Tern since 9 December 2026, newest first, each with its version number from v0.1.0 on, written for people who use Tern rather than people who build it. To get them, open **Software Update** and click **Update** beside Tern.

## v0.1.16 · 30 December 2026

- **The overview opens on the window you're in.** Tapping Super, using the hot corner or making a gesture used to open the overview with your previous window selected. Now the current one is, so pressing Enter takes you straight back to it. Super+Tab still starts on the previous window, for switching quickly between two. <!-- see: shell switcher show -->

## v0.1.15 · 30 December 2026

- **Tern now builds on niri 26.12.** niri is what arranges your windows, and its newest release has the live window previews and the Super tap that Tern used to need an unfinished version for. Everyone with Tern's own niri now gets this same release, with Tern's touchscreen gestures added. If you have it, this update builds it again, which takes about 10 minutes, and it's used from your next login.
- **Live previews without Tern's own niri.** Once your system's niri is 26.12 or newer, window previews and tapping Super for the overview work with it as it is. You only need Tern's own niri for touchscreen gestures, and for windows that glide when the on-screen keyboard opens.

## v0.1.14 · 30 December 2026

- **Notifications that stack.** When several notifications arrive together, they now gather into a neat stack with the newest in front, and urgent ones ahead of the rest. Point at the stack to spread it out and read them all; it waits while you do. They slide and settle smoothly as they come and go. <!-- see: settings notifications -->

## v0.1.13 · 26 December 2026

- **New 3D cards.** The 3D cards style is redrawn as a deck of slanted cards that fills the space beside the side panel. Each press of Tab sends the front card to the back while the rest step forward, round and round. Every card has its app's icon and name on it, and you can click any card you can see. Pick it under "Super+Tab style" in Settings → Overview. <!-- see: settings overview -->
- **Fixed: blinking previews.** Large previews of windows with something moving in them, such as a video, could flicker in the overview.

## v0.1.12 · 26 December 2026

- **Your Super+Tab style for the overview too.** If Super+Tab shows your windows as a carousel or 3D cards, the overview can now open the same way when you tap Super, use the hot corner or make a gesture. Turn on "Use this style for the overview too" in Settings → Overview. <!-- see: settings overview -->
- **Fixed: the wrong style after a quick second press.** Pressing Super+Tab again while the overview was still closing brought it back as the grid, whatever style you'd picked.

## v0.1.11 · 26 December 2026

- **A new look for the search, in five styles.** Pick one in Settings → UniBar: Slab, a tidy list under tabs; Grid, with large icons; Rail, with categories down the side; Shelf, which slides out of the bar; or Headline, which fills the screen in big type. The search now lists all your apps when it opens, and you can right-click any app to pin it. <!-- see: settings unibar -->
- **Browse your apps by category.** Click Internet, Games, Office and so on in the search to see just those apps. If you'd rather not have them, turn off "Software categories" in Settings → UniBar. <!-- see: shell search open -->
- **Get more software from the search.** A new shopping bag button opens Bazaar, the app store, when it's installed. <!-- see: shell search open -->

## v0.1.10 · 25 December 2026

- **Fixed: browsing your phone's files after its connection drops.** If your phone went out of reach while an app still had one of its files open, Browse files could keep failing with an sshfs error. Tern now clears the old connection and tries again by itself. <!-- see: settings kdeconnect -->

## v0.1.9 · 25 December 2026

- **Your phone, with KDE Connect.** A new KDE Connect page in Settings sets it up, pairs your phone and other computers, and lets you choose what each may do. Once one is paired, it shows on UniBar with its battery and as a tile in the overview's side panel, where you can ring it, send files or the clipboard, browse its files and open its messages. <!-- see: settings kdeconnect -->
- **A new font, Allo.** The Allo font now comes with Tern, from thin to black. Pick it in Settings → Theme, or use it in any other app. <!-- see: settings theme -->
- **Volume keys unmute.** Pressing volume up or down while the sound is muted now turns the sound back on.

## v0.1.8 · 22 December 2026

- **Your own background for the side panel.** In Settings → Overview, draw the overview's side panel on a colour of your own or a picture instead of the theme's colour. Side panel opacity sets how see-through it is, and the new "Fade from the left" fades it in from clear at its left edge. The clock and weather get a card of their own over it, so they stay easy to read. <!-- see: settings overview -->

## v0.1.7 · 22 December 2026

- **The week ahead, or hour by hour.** Click the weather in the overview's side panel and choose Week for the next seven days, or Hourly for the next twelve hours. Tern remembers which you picked, and every symbol in the forecast now moves like the one beside the clock. <!-- see: shell switcher show -->
- **Weather notifications.** Turn on "Notify when the weather updates" in Settings → Time & weather to get the weather now and today's forecast each time it updates. It's off unless you turn it on. <!-- see: settings time -->

## v0.1.6 · 22 December 2026

- **Tern's own wallpapers.** Eight new wallpapers come with Tern, and new installs start with the first, Migration. Pick another in Settings → Wallpaper, where they have a folder of their own, or click through them with the side panel's Wallpaper tile. If you already chose a wallpaper, it stays. <!-- see: settings wallpaper -->

## v0.1.5 · 22 December 2026

- **Change the wallpaper in one click.** A new Wallpaper tile sits under the other settings in the overview's side panel. Each click moves on to the next picture in your wallpaper's folder, and the tile shows the name of the one you're on. <!-- see: shell switcher show -->
- **Choose what's on the Settings card.** In Settings → Overview, the side panel's Settings card now has a cog: open it to show or hide any of the card's tiles and sliders. The tiles left close up into rows of two, and with everything hidden the card is left out. <!-- see: settings overview -->
- **Smooth opening and closing.** The options under the side panel's tiles, the weather forecast and UniBar's menus now slide open and shut instead of appearing and vanishing. Menus slide out of the bar, down from a bar at the top or up from one at the bottom. <!-- see: shell switcher show -->

## v0.1.4 · 21 December 2026

- **A new look out of the box.** New installs of Tern start with a new theme: dim mode, a blue accent, Material icons and the Adwaita fonts. Windows have thin purple borders, gentle gaps and rounded corners, with the BreezeX cursor. "Tern default" in Saved themes brings this look back any time. <!-- see: settings theme -->

## v0.1.3 · 21 December 2026

- **Weather that moves.** The weather in the overview's side panel is now a little animation: the sun's rays turn, stars twinkle beside the moon, clouds drift, rain and snow fall, lightning flashes and fog rolls by. It only moves while the overview is open. <!-- see: shell switcher show -->

## v0.1.2 · 21 December 2026

- **Notifications on UniBar.** A new bell on the bar shows how many notifications you have, or a moon while Do not disturb is on. Click it to see them, switch Do not disturb, or clear them all, without opening the overview. Show, hide or move it in Settings → UniBar. <!-- see: shell notifications toggle -->

## v0.1.1 · 21 December 2026

- **Fixed: updates not restarting the bar.** With the equalizer on, updating Tern wouldn't restart the bar, so you kept running the old version until you restarted it yourself. The equalizer now counts as part of Tern, and the update restarts the bar as it should.

## v0.1.0 · 21 December 2026

- **Version numbers.** Tern now has a version number, starting at v0.1.0, and every change from here on moves it up by one (v0.1.1, v0.1.2 and so on). Settings → System shows the version you have, and Software Update shows the version an update takes you to. <!-- see: settings system -->

## 21 December 2026

- **Fixed: Settings slow to close.** Tern Settings could take up to 20 seconds to close with Super+Q while it waited for the fingerprint reader or the printer service to answer. It now closes straight away.
- **Fit the side panel without scrolling.** A new setting shrinks the overview's side panel to fit your screen when its cards are too tall, so you don't have to scroll. Turn it on in Settings → Overview. <!-- see: settings overview -->
- **Fixed: the weather getting stuck.** After the laptop had been asleep, the bar and side panel could keep showing the temperature from hours earlier. The weather now updates as soon as it's due after waking, and tries again within a minute if the network isn't back yet.
- **A wallpaper picker in the side panel.** A new Wallpaper card in the overview shows six pictures from your wallpaper folder at a time on a curved strip. Use the arrows or scroll to glide through them, and click one to make it your wallpaper. <!-- see: shell switcher show -->
- **Fewer badges on single-workspace screens.** The overview's window cards leave off the workspace number on a monitor that has only one workspace. Turn the number back on in Settings → Overview. <!-- see: settings overview -->
- **A changelog in Software Update.** A new Changelog button in Software Update shows what's changed in Tern in plain words, newest first. Where a change shows somewhere on your desktop, a "See the change" button takes you there. <!-- see: app updates -->

## 19 December 2026

- **A tidier side panel.** Now playing shows the app's icon when a song has no cover art. The volume and brightness sliders use your accent colour. The battery bar is split into ten segments and turns yellow when low and red near empty. The battery now shows its real charge everywhere: if you limit charging to 80%, it says 80%, not 100%. The system graphs are smoother, with a choice of a history line or a simple bar for how busy things are right now. You can also set one screen brightness for when you're plugged in and another for when you're on battery. <!-- see: shell switcher show -->

## 18 December 2026

- **Fixed: fingerprint unlock giving up.** If you came back to the lock screen after a few minutes away, the fingerprint reader often stopped responding until you typed your password. The reader now rests between tries and wakes up when you touch a key, the mouse or the screen, or when the computer wakes from sleep.
- **A Network page in Settings.** See and change your Wi-Fi, wired connections, VPNs and hotspot in one place. You can forget saved networks, add a VPN from a file, share your connection as a hotspot, and set your own address and DNS if you need to. <!-- see: settings network -->
- **Screenshot or Record, one set of buttons.** The capture menu now has a simple Screenshot / Record switch above one row of Screen, Window and Area buttons. While recording, that row shows the time and a Stop button. <!-- see: shell screenshot toggle -->
- **Screen recording.** Record the whole screen, one window or an area you draw, with or without sound. A red dot and timer show in the bar while it records, and you get a notification with Play and Show in folder when it's saved. Ctrl+Alt+Shift+R records the screen and Shift+Print records an area. <!-- see: shell screenshot toggle -->
- **Wallpaper slideshow transitions, and no more black flash.** Slideshows can crossfade, slide, wipe, open like blinds and more, quickly or slowly. Wallpapers are also prepared ahead of time, so the overview no longer opens black for a moment with very large pictures. <!-- see: settings wallpaper -->
- **Easier window picking in the overview, and lock screen fixes.** Choose whether Enter, Space or either switches to the window you've selected. Super+Escape closes the overview, and Super+Up and Super+Down move between workspaces. Search gained a Software Update button. Fixed: a lock screen that had crashed could stop a new one from appearing. <!-- see: settings overview -->
- **Tern's own updates in Software Update.** Software Update now tells you when there's a new version of Tern, shows what changed, and updates it along with everything else. <!-- see: app updates -->
- **Send all your sound to a speaker or TV.** Cast everything your computer plays to a Chromecast, Google TV, Nest speaker or Sonos, from Settings → Sound. The music visualizer keeps working while you cast, and stays in time with the speaker. <!-- see: settings sound -->

## 17 December 2026

- **Double tap Super for the overview.** Choose whether one tap, two taps or no tap of the Super key opens the overview. Fixed: tapping Super to open the overview hadn't been working at all. <!-- see: settings overview -->
- **More visualizer scenes.** Four new styles (Polygon, Prism, Swarm and Terrain). The visualizer can move to a new style every minute on its own, or pick one at random. Its Now playing box has previous, play/pause and next buttons. <!-- see: shell switcher show -->

## 16 December 2026

- **A livelier visualizer.** It adjusts to the loudness of each song so quiet tracks still fill the screen, and every style kicks on the beat while the colours drift and jump with the music. <!-- see: shell switcher show -->
- **A fullscreen music visualizer.** A button on the Now playing card opens what's playing as a fullscreen light show, in seven styles built around your accent colour. Press Space or click for the next style. <!-- see: shell switcher show -->
- **A Sound page with an equalizer.** Settings → Sound covers your speakers and microphone, each app's volume, sound card settings and system sounds. It includes a ten-band equalizer with presets, drawn over a live picture of what's playing. The overview gained new looks too: a carousel and a deck of cards for Super+Tab, and your choice of colours for the windows. <!-- see: settings sound -->

## 14 December 2026

- **Choose where search opens.** With more than one monitor, search can open on all of them, on your main one, or on the one you're using. <!-- see: settings unibar -->

## 13 December 2026

- **A calculator in search.** Type a sum such as `200 * 15%` or `sqrt(2)` and the answer appears first. Press Enter to copy it. <!-- see: shell search query 12*12 -->
- **Fixed: some settings undoing themselves.** On some setups, changes on several Settings pages were quietly reverted. They now stick.
- **Touchscreen gestures.** A new Settings page for swipes in from each edge of the screen, and for three- and four-finger swipes and taps. Out of the box, swiping up from the bottom shows the keyboard, three fingers move between workspaces, and four fingers up opens the overview. <!-- see: settings gestures -->
- **The login screen's keyboard starts hidden.** On a touchscreen, its button is still there to show it.
- **Fixed: settings refused right after an update.** Until you logged out and back in after an update, the new swipe gesture could stop all your settings from loading. Tern now waits until you've logged back in before turning it on.
- **Swipe up from the bottom edge, anywhere.** Swiping up from the bottom of the screen opens the on-screen keyboard wherever UniBar is, and windows glide up smoothly to make room. <!-- see: settings gestures -->
- **Swipe up on UniBar for the keyboard.** A first version of the swipe gesture, for when UniBar is at the bottom of the screen. <!-- see: settings gestures -->
- **Shortcut keys on the on-screen keyboard.** Four keys along the top open search, the overview, a key combination or a command of your choice, each with an icon you pick. <!-- see: osk show -->
- **The on-screen keyboard on the lock and login screens.** So you can type your password on a touchscreen without a physical keyboard.
- **Choose whether windows move up for the keyboard.** Windows can move up out of its way, or stay where they are with the keyboard over them. <!-- see: settings input -->
- **On-screen keyboard see-through background.** Set how see-through it is, and see changes straight away, even while it's open. <!-- see: settings input -->
- **The on-screen keyboard slides in and out.** It now appears straight away and slides smoothly, without a strip of wallpaper flashing as windows resize. <!-- see: osk show -->
- **Emoji, Super and arrow keys on the on-screen keyboard.** An emoji picker that remembers your recent ones, a Super key, and up and down arrows. <!-- see: osk emoji -->
- **Tern's own on-screen keyboard.** It types in your keyboard layout, opens when you tap a text field on a touchscreen (with a number pad for numbers), and has a button on UniBar. <!-- see: osk show -->
- **Removed the Dynamic power profile.** Testing showed it used more energy than the standard Balanced and Power saver profiles, not less, so it's gone. Your computer's built-in power management already does this job well.

## 12 December 2026

- **Dynamic power profile tuning.** Changes to the experimental Dynamic profile after testing showed it using more energy than Balanced. It was later removed (see 13 December).
- **A power profile comparison test.** A tool that runs the same work under each power profile and reports how much energy each one used.
- **Tried out: a Dynamic power profile.** An experimental profile that tried to match the processor's speed to what you were doing. It was removed the next day after testing (see 13 December).
- **Updates keep the login screen current.** Updating Tern now rebuilds Tern's login screen too, if you use it.
- **Tern's login screen for new installs.** The installer now sets up Tern's own login screen. If you already use a different one, it asks before switching.
- **Fixed: logging in went straight back to the login screen.** A mistake in how the login screen started your session sent you straight back to it.
- **Tern's own login screen.** Your clock in your accent colour, your photo and password, buttons for other people, and Wi-Fi, keyboard layout and power along the bottom. Fingerprint login works too, and it remembers who logged in last.
- **A Language & region page.** Choose your language and how dates, times, numbers, money and measurements look. Changes apply the next time you log in. <!-- see: settings region -->
- **A hot corner for the overview.** Push the pointer into the top-left corner to open the overview. Pick a different corner or turn it off in Settings. It won't trigger while a game or video is fullscreen. <!-- see: settings overview -->
- **A Software Update app.** See and install updates for system packages and Flatpak apps in one place, with a notification when new ones arrive. If an update needs a restart, it offers one. <!-- see: app updates -->
- **A Printers page.** See your printers and what's printing, set a default, print a test page, and add printers found on your network. <!-- see: settings printers -->
- **Night light: a simple on and off.** A new Manual setting makes the night light switch just mean "warmer now" until you turn it off. It's the new default. <!-- see: settings displays -->
- **Fixed: uneven side panel tiles.** Long labels made some tiles taller than their neighbours. Fixed too: updating Tern while the night light was on didn't restart the bar. <!-- see: shell switcher show -->
- **Night light and Mode tiles in the side panel.** Turn the night light on, set its schedule and warmth, or switch between light, dim and dark, straight from the overview. <!-- see: shell switcher show -->
- **A tidier night light section.** Night light has its own clear section on the Displays page, so it no longer looks like it waits for the Apply button. <!-- see: settings displays -->
- **Night light.** Make the screen warmer in the evening, on a sunset-to-sunrise schedule or at times you choose, with a slider for how warm. <!-- see: settings displays -->
- **Light, dim and dark modes, and saved themes.** Pick a light, dim or dark look for Tern, and apps that follow your system's light or dark setting change with it. Save your favourite combination of colours, icons, fonts and cursor as a theme to come back to. <!-- see: settings theme -->

## 10 December 2026

- **More icons, fonts and cursors.** Three new icon sets for the bar, a download button for 35 cursor themes, and an installer option for a collection of fonts. <!-- see: settings theme -->

## 9 December 2026

- **A fresh look for the side panel.** A big clock and the date at the top with the weather beside them, then one rounded card for each section. Notifications have a Do not disturb switch, and small text is easier to read. <!-- see: shell switcher show -->
- **Getting the latest Tern from GitHub.** A new `tern pull` command downloads the newest version of Tern and installs it, listing what's new as it goes.
