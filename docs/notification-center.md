# Notification Center

Norbanner shows what Windows keeps in Action Center, through
`UserNotificationListener`. It has no integration with any particular app:
Gmail, Telegram or any other site or program appears when it publishes a
Windows toast notification.

## What Windows allows

- **Consent.** Windows asks once; access can be revoked under
  Settings > Privacy & security > Notifications.
- **No change events without package identity.** For an unpackaged process,
  subscribing to `NotificationChanged` fails with `0x80070490`, so the shell
  polls: every 2 seconds while the panel is open and every 8 while it is not.
  The release build has an identity package;
  whether events then arrive has not been tested.
- **Only what is kept.** A notification Windows never stores in Action Center
  (a silent pop-up, an app's own window, a site that was not allowed to
  notify, anything suppressed before it is stored) cannot be read.
- **Text only.** The listener gives a toast's text lines, its app and time.
  Images, buttons and reply fields are not available, and a notification
  cannot be opened in its app from here.
- **Dismiss and Clear** remove notifications from Windows too.
  Windows refuses to clear all at once for an unpackaged process, so Norbanner
  then removes them one by one.
- **Grouping:** one card per application. A closed card previews its three
  newest; click it to show them all.
