# Loot Scout

Loot Scout is a free app that tells you when paid games go free. Twice a day it checks Epic Games, Steam, Xbox, GOG and more. When it finds something, you get a notification that takes you straight to the claim page.

It comes in two versions, both in this repository:

| | Windows version | Phone version |
|---|---|---|
| **Works on** | Windows 10 and 11 | iPhone, iPad and Android |
| **Get it** | [Download the latest version](../../releases/latest) | [Put it online yourself](phone/README.md#put-it-online) with a free Cloudflare account. It's new, and there's no public link yet |
| **Needs Cloudflare** | No | Yes, to run its server. The free plan is enough |
| **What it is** | An app that waits by the clock | An app you add to your Home Screen from a link, with no app store |
| **Who does the checking** | Your PC, using about 2 MB of memory | A small server on Cloudflare, so your battery doesn't have to |
| **Games you already own** | Skipped, because it can see your Steam and Epic libraries | Listed, because phones can't see your libraries. Press **Skip** |
| **Instructions** | [On this page](#the-windows-version) | [On the phone version's page](phone/README.md) |

You can use either one or both. They don't share what you've claimed.

![Loot Scout's window with five free games ready to claim](docs/window.png)

![The phone version showing the free games, how to claim one, and the games already claimed](phone/phone.png)

*The games in these pictures are made up.*

## What it does

- **Checks twice a day.** Epic Games, Steam, Xbox and GOG, plus Ubisoft, EA, Battle.net and PlayStation. You choose the times.
- **Tells you.** The notification shows the game, what it usually costs and when it stops being free.
- **Takes you to the claim.** Press **Claim** and the game's page opens in the store's own app or your browser. Finish there and it's yours to keep.
- **Reminds you.** If the clock is running out on a game you haven't claimed, you get a last call.
- **Skips games you own.** On Windows, it looks at your Steam and Epic libraries first.
- **Stays out of the way.** On Windows, it uses about 2 MB of memory while it waits, and it won't check in the middle of a full-screen game.

## Why doesn't it claim the games by itself?

Steam and Epic don't allow it. Their rules ban programs that press their buttons for you, and breaking them can cost you your account. So Loot Scout takes you to the right page, and you press the store's button yourself.

## The phone version

It works like the Windows version: the same stores, the same notifications and the same last call before a game runs out. Its code, how to get it on your phone and how to use it are in the [phone folder](phone/README.md).

**It needs [Cloudflare](https://www.cloudflare.com) to run.** A small server checks the stores and sends the notifications, because a phone app like this one can't do that while it's closed. The server runs on Cloudflare's free plan. There's no public link yet, so for now you set it up with your own free account: [here's how](phone/README.md#put-it-online). The Windows version doesn't need any of this.

It has passed its tests in phone-sized browsers, but it hasn't been tried on a real phone yet.

## The Windows version

### What you need

- Windows 10 or 11, 64-bit
- Microsoft Edge WebView2, which draws the window. Windows 11 has it, and so do most Windows 10 PCs. If yours doesn't, Loot Scout offers to open Microsoft's download page
- An account at each store you want games from

**Tried so far:** one PC with Windows 11. It has found real giveaways on Epic Games, Steam, GOG and a few smaller stores. Xbox had none at the time, so that part has only been tested with saved pages. If it misses a game, [say so here](../../issues).

### Install it

1. Go to the [download page](../../releases/latest). Under **Assets**, click **LootScout.zip**.
2. Open your Downloads folder, right-click the zip, and choose **Extract All**. Pick a folder you'll keep, because Loot Scout runs from there.
3. Open the new folder and double-click **LootScout**, the one with the treasure chest.
4. If Windows says it protected your PC, choose **More info**, then **Run anyway**. Windows does that with apps it hasn't seen before. All the code is here if you want to read it first.

The window opens and checks the stores right away. Loot Scout also adds itself to the Start menu and starts with Windows, so it can keep looking. You can turn that off in **Settings**.

### Use it

1. When a game goes free, you get a notification. Press **Claim**. If several are free at once, press **Show me** to see the list.
2. The store opens at the right page. Finish there:

| Store | What to press |
|---|---|
| Epic Games | **Get**, then **Place Order**. The total should say $0.00 |
| Steam | **Add to Account** |
| Xbox | **Get**. The price should say Free |
| GOG | **Go to giveaway**, then **Add to library**. GOG signs you up for its emails when you do |
| PlayStation | **Add to Library** |
| Anywhere else | Follow the steps on the page |

3. Look under **Claimed** to see what you've picked up and what it would have cost.

To open Loot Scout yourself, click the treasure chest by the clock. It may be behind the small arrow. The chest is open when games are waiting. Closing the window doesn't stop the checks.

### Settings

| Setting | What it changes |
|---|---|
| **Stores** | Which stores to check. *Smaller stores*, such as itch.io and IndieGala, start off because they're mostly tiny games |
| **Check every day at** | The two check times. They start as 9:30 AM and 7:30 PM |
| **Start with Windows** | Turn it off and Loot Scout only checks after you open it |
| **Games that usually cost** | Leaves out games below the price you pick |
| **Free add-ons** | Extra content for games you already have. Starts off |
| **I have Game Pass** | Includes offers that need a membership. Starts off |
| **Xbox free weekends** | Notifications for games you can play for a few days but not keep. Starts off |
| **Open games in the store's own app** | Turn it off to use your browser instead |

### What it knows about you

This is about the Windows version. The phone version has [its own page on this](phone/README.md#what-it-knows-about-you).

Loot Scout never asks for a password and never signs in to anything. It reads the same public pages anyone can see. The stores are told your country and time zone, so prices and end times are right. To skip games you own, it reads the lists that Steam and Epic keep on your PC, and nothing from them is sent anywhere. There are no ads and no tracking.

What it saves goes in the `data` folder next to the app.

### If something isn't right

- **No notifications?** In **Settings**, press **Show one**. If nothing appears, Windows has notifications turned off, or Do Not Disturb is on.
- **You claimed a game and it's still listed?** Press **I got it**.
- **It lists a game you already have?** It can only see your Steam and Epic libraries, and only if their apps are installed and up to date. Press **Skip** for the rest.
- **You're outside the US?** Epic, Steam and GOG are checked for your country. Xbox is checked in the US store, so its offers may differ where you live.
- `log.txt` in the `data` folder has the details. Add it if you [report a problem](../../issues).

To remove Loot Scout, open **Settings**, press **Remove**, then delete its folder.

## For developers

`LootScout.exe` is written in Rust and does four jobs, each as its own process:

| Started as | Job | Runs for |
|---|---|---|
| `LootScout.exe --agent` | The icon by the clock. It sleeps until the next check | All day |
| `LootScout.exe --check` | One look at every store | A few seconds |
| `LootScout.exe` | The window, drawn by WebView2 | While it's open |
| `LootScout.exe lootscout:...` | A button on a notification | An instant |

Where the games come from:

| Store | Source |
|---|---|
| Epic Games | The feed behind Epic's own Free Games page |
| Steam | Steam's search for items at 100% off, then each item's page |
| Xbox and Microsoft Store | xbox.com's deals, sorted by discount |
| Xbox free weekends | The Free Play Days posts on Xbox Wire |
| GOG | GOG's public catalogue |
| Everything else | [GamerPower.com](https://www.gamerpower.com)'s free API |

The phone version is described in [its own folder](phone/README.md#for-developers). It uses the same rules, from `src/core`.

The tests run on any system with `cargo test`. To build the Windows program on Linux or WSL, install mingw-w64 and Rust's `x86_64-pc-windows-gnu` target, then run `cargo build --release --target x86_64-pc-windows-gnu`. Put Microsoft's `WebView2Loader.dll` beside the finished program. It comes in the [WebView2 package](https://www.nuget.org/packages/Microsoft.Web.WebView2).

## License and credits

Loot Scout is free software. You may use, share and change it under the GNU General Public License, version 2 or any later version (see [LICENSE.txt](LICENSE.txt)). You may also share it together with Microsoft's `WebView2Loader.dll`, which keeps its own license. Loot Scout comes with no warranty.

It isn't made, sponsored or endorsed by Epic Games, Valve, Microsoft, GOG, GamerPower or any other store.

Some listings come from [GamerPower.com](https://www.gamerpower.com). The lettering is [Archivo](https://github.com/Omnibus-Type/Archivo), under the SIL Open Font License. The other parts it's built from, and their licenses, are in [Other licenses.txt](Other%20licenses.txt).
