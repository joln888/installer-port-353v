# Port Games Installer

Scan your mounted TF2 card or USB drives for your own legally owned PC and Android port game data folders (such as GTA: San Andreas, Stardew Valley, Torchlight II, Fallout: New Vegas, Plants vs. Zombies, and PAL), and install the matching Gizlet Store launchers in one click.

## Highlights

- **6 catalog titles**: Bundled with the current Gizlet Store detection rules (`rules/asset-rules.json`) for Port Games.
- **Stateless L1 index matching**: Queries Gizlet OS's L1 volume file index purely in memory without modifying your files or writing rules into the system asset database.
- **Single & batch installs**: Press `A` to install the highlighted game or `X` to install every matched game. Devices with the system confirmation layer queue everything after one prompt; **devices without it (such as the RG353V on current firmware) are taken to that game's Gizlet Store page instead — press A there to install, then come back for the next one**.
- **How to answer the confirmation bar**: After you press A, the bar draws 3 direction keys. **Enter those 3 directions in the order shown first, then press A.** Pressing A right away or getting the order wrong blocks further confirmations until the handheld restarts (the app then tells you to restart). B cancels.
- **Instant launch**: Already-installed games that are ready to play can be launched directly with `A`.
- **On-demand index refresh**: Press `Y` anytime after swapping a TF2 card or USB drive to refresh L1 storage indexes.

## Required Permissions

Enable these permissions in **App Details → Permissions** on Gizlet OS (v0.30.0+):

- `apps.read` — detect already-installed games and playability status
- `apps.launch` — launch installed games directly
- `status.read` — show live Store download and install progress
- `assets.scan` — inspect volume L1 index status, refresh indexes, and run stateless rule matching
- `store.install` — queue confirmed Store installs
- `system.open` — on devices without the confirmation layer, open the game's Gizlet Store page to finish the install there

No ROMs, BIOS files, or copyrighted game assets are included with this application.
