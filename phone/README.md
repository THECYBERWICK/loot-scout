# Loot Scout for phones

The phone version of [Loot Scout](../README.md), for iPhone and Android. It's a web app: you open a link, add it to your Home Screen, and it works like any other app, notifications included.

**It needs [Cloudflare](https://www.cloudflare.com) to run.** A small server checks the stores and sends the notifications, and it runs on Cloudflare's free plan. There's no public link yet, so for now you [put it online yourself](#put-it-online) with your own free account.

**It's new.** It has passed its tests in phone-sized browsers, but it hasn't been tried on a real phone yet.

![Three phones showing the free games, how to claim one, and the games already claimed](phone.png)

*The games in this picture are made up.*

## Put it online

You need a GitHub account and a free [Cloudflare](https://dash.cloudflare.com/sign-up) account.

1. Fork this repository.
2. In Cloudflare, open **Workers & Pages**, choose **Create application**, then **GitHub**, and pick your fork.
3. Set the root directory to `phone`. It may be called **Path**, under **Advanced settings**. Leave the build command empty and the deploy command as `npx wrangler deploy`.
4. Choose **Save and Deploy**. Your link looks like `loot-scout.your-name.workers.dev`.

There are no keys to set up, because the server makes its own the first time it runs. It's built to stay within Cloudflare's free plan.

## Put it on your phone

**iPhone or iPad** (iOS 16.4 or newer)

1. Open your link in Safari.
2. Tap the dots beside the address, then **Share**. On iOS 18 and older, tap **Share** right away.
3. Scroll down, tap **Add to Home Screen**, then **Add**.
4. Open Loot Scout from its new icon and press **Turn on notifications**. iPhones only allow notifications from apps on the Home Screen.

**Android**

1. Open your link in Chrome.
2. Press **Install**, or open Chrome's menu and tap **Add to Home screen**, then **Install**.
3. Open Loot Scout and press **Turn on notifications**.

## How it differs from the Windows app

- A small server checks the stores and sends the notifications, so your phone's battery doesn't have to.
- It can't see which games you own or what you claimed on your PC. Press **Skip** for games you already have.
- Claiming works the same way: it takes you to the store's page, and the last tap is yours.

## Use it

1. A notification tells you when a game goes free. Tap it to see the game, or press **Claim** on Android to go straight to the store.
2. Finish on the store's page:

| Store | What to press |
|---|---|
| Epic Games | **Get**. If it warns that the game won't run on your phone, press **Continue**. Then **Place Order**. The total should say $0.00 |
| Steam | **Add to Account** |
| Xbox | **Get**. The price should say Free |
| GOG | **Go to giveaway**, then **Add to library**. GOG signs you up for its emails when you do |
| PlayStation | **Add to Library** |
| Anywhere else | Follow the steps on the page |

3. Come back and press **I got it**. The game moves to **Claimed**.

**Settings** has the check times, the stores, and which games to leave out.

## What it knows about you

There is no account, and it never asks for a name, an email address or a password. What you claim, skip and choose in Settings is kept on your phone.

If you turn notifications on, the server also keeps your phone's notification address, its country and time zone, your settings, and which games you claimed or skipped. Turning notifications off deletes all of it.

## For developers

| Folder | What's in it |
|---|---|
| `public` | The app: one page, its style, its script, and the service worker that shows notifications |
| `src` | The server, a Cloudflare Worker with one Durable Object. It keeps a list per country, wakes itself up when a phone is due, and sends web push |
| `core` | The rules, compiled to WebAssembly from the same Rust code as the Windows app, so both find the same games and say the same things |

`npm install` and `npm test` run the server in Cloudflare's own runtime and the app in Chrome, with stand-ins for the stores and the notification services. `cargo test` in `core` tests the rules. After changing `core` or `public`, run `./build.sh`, which rebuilds `src/core.wasm` and tells phones there's a new version.

The licenses of the parts it's built from are in [public/licenses.txt](public/licenses.txt) and [Other licenses.txt](../Other%20licenses.txt).
