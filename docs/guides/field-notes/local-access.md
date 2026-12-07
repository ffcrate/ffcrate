# Lock and unlock the workspace

Build a lock screen that checks the unlock result before allowing anyone to restore a draft.

## Try a wrong code and the right one {#try-the-access-flow}

Enter `0000` and choose `Unlock notes`. The workspace stays locked. Enter `2048` and try again. Save a draft, choose `Lock notes`, then unlock and choose `Restore draft`. Reload the page. It should ask you to unlock again.

## Check the lock before handling an action {#put-the-guard-in-the-scene}

The JSX shows a masked input and an unlock button. In the scene's update handler, accept only lock-screen actions while the workspace is locked. That check also blocks a draft action delivered through another control or shortcut.

{{source src/lib.rs#locker-view}}

{{source src/lib.rs#local-access}}

## Ask the operating system to verify the user {#use-device-verification-for-an-installed-app}

The preview uses a public test code. For an installed app, call `ffcrate::local_auth::Policy::DeviceOwner` on a supported host. Start the request from a UI action and wait for the result before opening the workspace. Protect sensitive files separately with the operating system's data protection. [Apple LocalAuthentication](https://developer.apple.com/documentation/localauthentication/lapolicy/deviceownerauthentication)

```sh
cargo run --locked --offline -p ffcrate-field-notes --features device-auth --example device-access
```

{{source src/device_access.rs#device-verification}}

## Sign in to a server account {#keep-the-authentication-boundary-clear}

Device verification checks whether the person at the screen can unlock the device. If the app also needs a server account, use AuthSession to start OAuth in the browser. The server verifies that session before it grants access to account data. [AuthSession](/api/#ffcrate-auth-session) · [OAuth for native apps](https://datatracker.ietf.org/doc/html/rfc8252)
