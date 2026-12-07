import { showStartupFailure } from "./diagnostics.js";

try {
  const { started } = await import("./storybook.js");
  await started;
} catch (error) {
  showStartupFailure(error);
}
