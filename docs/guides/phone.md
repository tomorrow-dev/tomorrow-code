# My phone

Follow and steer your agents from your phone through the web client that the `tmrw` daemon serves.

1. Make the daemon reachable privately. On a server, use Tailscale Serve (or an SSH tunnel): [Web and phone](web-and-phone.md#reach-it-from-another-device). The daemon refuses to be exposed openly.
2. Pair the phone. In a paired browser, open **System**, then **Pair a device**: a QR code appears. From a terminal, `tmrw web pair` prints a QR code and the code. The code is valid five minutes and works once.
3. Scan it with the phone camera. The browser stays paired.
4. Install it as an app from the browser menu ("Add to home screen"): [Install it as an app](web-and-phone.md#install-it-as-an-app).

Notifications (including Telegram) are covered in [Notifications](web-and-phone.md#notifications). If the QR code points at `127.0.0.1`, no private address is set up yet: step 1 fixes it.
