## Record the current screen {#baseline}

Pick a route or workflow in the existing React Native app. Record its inputs, visible states, actions, saved data and where Back takes the user. Use the same test account or fixtures for the port.

- Check the RN version, the lockfile and the FFCrate SDK revision. For Expo include its SDK version, app configuration and config plugins.
- List the imports, native modules, permissions and platform-specific files the route uses. Include calls made by hooks and services.

## Choose where to run the pilot {#comparison}

- **Separate app.** Use the [mobile host guide](/guides/ship/mobile-host/) to build the route with its own test data. This is the shortest path to testing layout, actions and keyboard behavior.
- **Inside the existing app.** Use [Embedded](/api/#ffcrate-brownfield) if the route needs the current app's navigation or services. The iOS or Android host supplies the canvas, forwards input and runs scene commands. Prove focus, input and lifecycle behavior on both hosts before switching traffic.

## Inventory dependencies with the CLI {#plan}

From the FFCrate checkout, pass the path to your React Native workspace. In a monorepo, add `--package apps/mobile` with the path to your app.

```sh
python3 tools/agent/ffcrate-agent migrate ../orders
```

The [migration tool](/migrate/tool/) can also generate a Rust pilot for supported JSX and local state. Use the `manual` entries in `migration-report.json` to plan the rest.

## From TextInput to Field {#scene}

`Field` combines the label and multiline editor. `Button` exposes the accessible button role and disabled state. The [full example](/migrate/react-native/draft-form/) compares both versions and covers what happens when the user types after saving.

### React Native {#move-view}

[Read the React Native form](/migrate/react-native/draft-form/#react-native)

### FFCrate {#move-input}

{{example recipe:react-native-order-note}}

## Match the APIs your route uses {#replacement-map}

Open the relevant example above, then check the package pages below for supported features. Keep an adapter for requirements the target host still needs, such as Android FCM or Rive state machines.

## Keep routes, data and native services working {#data}

Keep the existing store identity and compatible signing configuration for an in-place update. Check that the signed candidate can read the app's saved data and session. Verify existing deep links and permissions from a cold start.

Use typed requests for native modules. Test denial and cancellation separately. If two versions of the screen can run during rollout, both need to read the saved data.

## Verify the route before switching {#verification}

Replay the original scenario with the same inputs. Use [FFCrate Testkit](/guides/ship/verify/) for deterministic scene checks and native builds for OS behavior. Each example includes its own checks. For an update of a released app, include installation over the existing build and reopening saved data.

## Source references {#references}

- [React Native version upgrade guide](https://reactnative.dev/docs/upgrading) and [community Upgrade Helper](https://react-native-community.github.io/upgrade-helper/) for checking the source version and native template diffs.
- [Callstack's brownfield upgrade walkthrough](https://www.callstack.com/blog/how-to-upgrade-react-native-in-a-brownfield-application) for build configuration and native checks.
