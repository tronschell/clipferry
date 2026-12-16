# Clipferry

Copy on your iPhone, paste on Windows.

![Copy on the iPhone, double-tap the back, paste on Windows](docs/how-it-works.svg)

Clipferry is a small tray app for Windows. An iPhone Shortcut sends it whatever you copied, text or a screenshot, and it lands on the Windows clipboard ready to paste. Everything it receives is also saved to a folder.

<img src="docs/app.png" width="400" alt="The Clipferry window: status, links, and the received items">

## Install on Windows

1. Download `clipferry.exe` from [Releases](../../releases/latest) and put it in a folder of its own. It keeps its secret (`token.txt`) and everything it receives (`received`) next to itself.
2. Run it. Windows asks two things the first time:
   - **SmartScreen** (the exe is not signed): choose **More info**, then **Run anyway**.
   - **Firewall**: allow it on **private networks**.
3. The window opens and a round white icon appears in the tray. Closing the window with **✕** keeps Clipferry running; click the tray icon to open it again, right-click it to quit.

## Install on iPhone

The iPhone side is a Shortcut with two actions. It needs the link that Clipferry shows.

**1. Get the link onto the phone.** In Clipferry, click the QR icon on the **Wi-Fi** row. The icon next to it copies the link instead. Point the iPhone camera at the code, press and hold the link that appears, and choose **Copy Link**.

<img src="docs/app-qr.png" width="400" alt="Clipferry showing the QR code for the Wi-Fi link">

**2. Build the Shortcut.** Open the **Shortcuts** app and tap **+**.

*With a prompt* (iOS 27 on an iPhone with Apple Intelligence): copy this prompt and paste it into **Describe a Shortcut**.

```text
Make a shortcut named Clipferry with exactly two actions. First, Get Clipboard. Second, Get Contents of URL with the URL PASTE-LINK-HERE, Method set to POST, Request Body set to File, and the File set to the Clipboard from the first action. Do not add any other actions, and do not show a result.
```

Copying the prompt replaced the link, so scan the QR code again, copy the link, and paste it over `PASTE-LINK-HERE` before you send the prompt. Then check that the result matches the picture below, and fix any setting that differs.

*By hand* (any iPhone): add these two actions.

<img src="docs/shortcut.svg" width="460" alt="The two Shortcut actions and their settings">

- **Get Clipboard**
- **Get Contents of URL**: paste the link, then expand the action and set **Method** to `POST`, **Request Body** to `File`, and **File** to `Clipboard`.

Name it `Clipferry`.

**3. Give it a trigger.** Open **Settings → Accessibility → Touch → Back Tap → Double Tap** and pick `Clipferry`. On an iPhone with an Action Button you can assign it there instead.

The first time it runs, iOS asks whether the Shortcut may connect to your PC and read the clipboard. Tap **Allow**.

## Use it

1. Copy something on the iPhone, or take a screenshot and tap **Copy**.
2. Double-tap the back of the phone.
3. Press `Ctrl+V` on the PC.

The Clipferry window lists what arrived, newest first, with its size and a folder icon that shows the file in File Explorer. **Open folder** opens everything it has saved.

## What the status means

| The window says | What is happening |
| --- | --- |
| ● Listening 8765 | Clipferry is running and waiting for the phone. |
| ○ Not listening | It could not start, for the reason shown underneath. The usual one is a second copy already running. |
| Wi-Fi / Tailscale: Not connected | The PC has no address on that network, so the phone cannot reach it that way. |
| Tailscale: Not installed | Tailscale is not on this PC. **Install** opens its download page. Clipferry keeps checking, so the row updates by itself afterwards. |
| N rejected, wrong link | Something called Clipferry with the wrong secret. Check the link in the Shortcut. |
| Last failed: … | The last thing the phone sent could not be used, for the reason shown. |

## Tailscale

Tailscale is optional. Without it, use the **Wi-Fi** link; that is all the install steps above need.

On Wi-Fi alone, the phone and the PC must be on the same network, the traffic is not encrypted, and the link breaks if your router gives the PC a new address. [Tailscale](https://tailscale.com) removes all three: it works from anywhere, it is encrypted, and the address never changes. No port forwarding is needed either way.

1. Install Tailscale on the PC and on the [iPhone](https://tailscale.com/download/ios), and sign in to the same account on both. For the PC, click **Install** on Clipferry's **Tailscale** row; it opens the [download page](https://tailscale.com/download/windows).
2. Clipferry notices by itself. The **Tailscale** row changes from **Not installed** to **Not connected**, and then to an address once you are signed in.
3. Click the QR icon on the Tailscale row and use that link in the Shortcut instead of the Wi-Fi one.

Leave Tailscale switched on in the iPhone's VPN settings.

## Limits

- iOS does not let apps read the clipboard in the background, so one tap on the phone is always needed.
- It only goes from iPhone to Windows.
- Text, PNG, JPEG and HEIC photos work. HEIC photos are saved as JPEG.
- Anyone with the link can put things on your clipboard. To replace it, quit Clipferry, delete `token.txt`, and start it again.

## Build from source

Needs Rust 1.100.

```powershell
cargo build --release
```

`test.ps1` starts `clipferry.exe` from the project folder and checks that text and images reach the clipboard and the `received` folder.

Icons are from [Lucide](https://lucide.dev) (ISC).
