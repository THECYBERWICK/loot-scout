// Web push, by the standards: RFC 8291 seals a message so only one phone can read it, and
// RFC 8292 signs the request so the phone's notification service knows who is asking.
const utf8 = (s) => new TextEncoder().encode(s);
const P256 = { name: "ECDH", namedCurve: "P-256" };

const b64 = (bytes) => btoa(String.fromCharCode(...new Uint8Array(bytes))).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
const unb64 = (s) => Uint8Array.from(atob(s.replaceAll("-", "+").replaceAll("_", "/")), (c) => c.charCodeAt(0));

function glue(...parts) {
  const all = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  parts.reduce((at, p) => (all.set(p, at), at + p.length), 0);
  return all;
}

// The only places a notification is ever sent: Google, Apple, Mozilla and Microsoft.
const SERVICES = [/^(fcm\.googleapis|jmt17\.google)\.com$/, /\.push\.apple\.com$/, /\.push\.services\.mozilla\.com$/, /\.notify\.windows\.com$/];
export const isApple = (endpoint) => SERVICES[1].test(new URL(endpoint).hostname);

/** Checks what a browser says is its notification address. Null if it isn't one. */
export async function address(sub) {
  try {
    const { endpoint, keys: { p256dh, auth } } = sub;
    const url = new URL(endpoint);
    if (url.protocol !== "https:" || url.port || url.username || endpoint.length > 1000 || !SERVICES.some((s) => s.test(url.hostname))) return null;
    if (unb64(auth).length !== 16) return null;
    await crypto.subtle.importKey("raw", unb64(p256dh), P256, false, []);
    return { endpoint, p256dh, auth };
  } catch {
    return null;
  }
}

async function derive(salt, secret, info, length) {
  const key = await crypto.subtle.importKey("raw", secret, "HKDF", false, ["deriveBits"]);
  return new Uint8Array(await crypto.subtle.deriveBits({ name: "HKDF", hash: "SHA-256", salt, info }, key, length * 8));
}

export async function seal(message, { p256dh, auth }) {
  const theirs = unb64(p256dh);
  const pair = await crypto.subtle.generateKey(P256, true, ["deriveBits"]);
  const ours = new Uint8Array(await crypto.subtle.exportKey("raw", pair.publicKey));
  const shared = await crypto.subtle.deriveBits({ name: "ECDH", public: await crypto.subtle.importKey("raw", theirs, P256, false, []) }, pair.privateKey, 256);
  const secret = await derive(unb64(auth), shared, glue(utf8("WebPush: info\0"), theirs, ours), 32);
  const salt = crypto.getRandomValues(new Uint8Array(16));
  const key = await crypto.subtle.importKey("raw", await derive(salt, secret, utf8("Content-Encoding: aes128gcm\0"), 16), "AES-GCM", false, ["encrypt"]);
  const iv = await derive(salt, secret, utf8("Content-Encoding: nonce\0"), 12);
  // The 2 marks the end of the last piece, and there is only one.
  const sealed = await crypto.subtle.encrypt({ name: "AES-GCM", iv }, key, glue(utf8(message), [2]));
  return glue(salt, [0, 0, 16, 0], [ours.length], ours, new Uint8Array(sealed));
}

const SIGN = { name: "ECDSA", namedCurve: "P-256" };

/** The key pair this server signs with, as text to keep. */
export async function makeKeys() {
  const pair = await crypto.subtle.generateKey(SIGN, true, ["sign", "verify"]);
  return JSON.stringify({ public: b64(await crypto.subtle.exportKey("raw", pair.publicKey)), private: await crypto.subtle.exportKey("jwk", pair.privateKey) });
}

export async function openKeys(kept) {
  const k = JSON.parse(kept);
  return { public: k.public, private: await crypto.subtle.importKey("jwk", k.private, SIGN, false, ["sign"]) };
}

/** Who is sending, in the form a notification service asks for. Good for half a day. */
export async function passport(endpoint, from, keys, now) {
  const part = (o) => b64(utf8(JSON.stringify(o)));
  const said = `${part({ typ: "JWT", alg: "ES256" })}.${part({ aud: new URL(endpoint).origin, exp: now + 12 * 3600, sub: from })}`;
  const signature = await crypto.subtle.sign({ name: "ECDSA", hash: "SHA-256" }, keys.private, utf8(said));
  return `vapid t=${said}.${b64(signature)}, k=${keys.public}`;
}
