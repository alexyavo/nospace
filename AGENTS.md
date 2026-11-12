# Completion workflow

Once the work reaches a stable state that has been tested and confirmed working, always build and install the latest local version of nospace before considering the task complete.

Use `./install-nospace.sh` to install both the app and its matching CLI. Preserve the existing signing identity with `NOSPACE_CODESIGN_IDENTITY` when available, restart nospace after installation, and verify that the updated app is running and the CLI can communicate with it.

If tests or verification fail, fix the problem before installing. If installation or verification is blocked, report the blocker explicitly rather than claiming the task is complete.
