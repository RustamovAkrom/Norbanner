//! Windows notification listener integration via `UserNotificationListener`.
//!
//! `UserNotificationListener` requires package identity (MSIX / sparse package)
//! on Windows 10/11. When running unpackaged or when access is denied, this
//! module reports [`NotificationAccess::Unsupported`] or [`NotificationAccess::Denied`]
//! gracefully without crashing or polling.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use windows::{
    Foundation::TypedEventHandler,
    UI::Notifications::{
        KnownNotificationBindings,
        Management::{UserNotificationListener, UserNotificationListenerAccessStatus},
        NotificationKinds, UserNotification, UserNotificationChangedEventArgs,
    },
};

/// A single toast notification retrieved from Windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationItem {
    pub id: u32,
    pub app_id: String,
    pub app_name: String,
    pub title: String,
    pub body: String,
    /// Creation time as Windows FILETIME (100-ns intervals since 1601-01-01), or 0.
    pub timestamp: i64,
}

/// Notifications grouped by application for the Notification Center UI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationGroup {
    pub app_id: String,
    pub app_name: String,
    pub items: Vec<NotificationItem>,
}

/// Current access state for `UserNotificationListener`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotificationAccess {
    Allowed,
    Denied,
    Unspecified,
    Unsupported(String),
}

impl NotificationAccess {
    pub fn is_allowed(&self) -> bool {
        matches!(self, Self::Allowed)
    }
}

/// Group notifications by `app_id` (falling back to `app_name`), preserving
/// newest-first order within each group and ordering groups by their newest item.
pub fn group_by_app(items: &[NotificationItem]) -> Vec<NotificationGroup> {
    let mut map: BTreeMap<String, NotificationGroup> = BTreeMap::new();
    for item in items {
        let key = if !item.app_id.is_empty() {
            item.app_id.clone()
        } else if !item.app_name.is_empty() {
            item.app_name.clone()
        } else {
            "unknown".to_string()
        };
        let entry = map.entry(key).or_insert_with(|| NotificationGroup {
            app_id: item.app_id.clone(),
            app_name: if item.app_name.is_empty() {
                "System".to_string()
            } else {
                item.app_name.clone()
            },
            items: Vec::new(),
        });
        entry.items.push(item.clone());
    }

    let mut groups: Vec<NotificationGroup> = map.into_values().collect();
    for group in &mut groups {
        group.items.sort_by_key(|a| std::cmp::Reverse(a.timestamp));
    }
    groups.sort_by(|a, b| {
        let ta = a.items.first().map(|i| i.timestamp).unwrap_or(0);
        let tb = b.items.first().map(|i| i.timestamp).unwrap_or(0);
        tb.cmp(&ta)
    });
    groups
}

type OnChangeCallback = Arc<Mutex<Option<Box<dyn Fn() + Send + Sync>>>>;

/// Service managing `UserNotificationListener` and its event subscription.
pub struct NotificationService {
    listener: Option<UserNotificationListener>,
    access: NotificationAccess,
    token: Option<i64>,
    on_change: OnChangeCallback,
}

impl NotificationService {
    /// Create a new `NotificationService` and attempt to connect to `UserNotificationListener`.
    pub fn new() -> Self {
        let on_change: OnChangeCallback = Arc::new(Mutex::new(None));
        match UserNotificationListener::Current() {
            Ok(listener) => {
                let access = Self::request_access_sync(&listener);
                let mut svc = Self {
                    listener: Some(listener),
                    access,
                    token: None,
                    on_change,
                };
                if svc.access.is_allowed() {
                    svc.subscribe();
                }
                svc
            }
            Err(err) => Self {
                listener: None,
                access: NotificationAccess::Unsupported(err.message().to_string()),
                token: None,
                on_change,
            },
        }
    }

    /// Set a callback invoked whenever Windows notifies of a notification change.
    pub fn set_on_change<F>(&mut self, cb: F)
    where
        F: Fn() + Send + Sync + 'static,
    {
        if let Ok(mut guard) = self.on_change.lock() {
            *guard = Some(Box::new(cb));
        }
    }

    pub fn access(&self) -> &NotificationAccess {
        &self.access
    }

    /// Re-request access from Windows (e.g. after the user grants permission in Settings).
    pub fn request_access(&mut self) -> &NotificationAccess {
        if let Some(listener) = &self.listener {
            self.access = Self::request_access_sync(listener);
            if self.access.is_allowed() && self.token.is_none() {
                self.subscribe();
            }
        }
        &self.access
    }

    fn request_access_sync(listener: &UserNotificationListener) -> NotificationAccess {
        match listener.RequestAccessAsync() {
            Ok(op) => match op.join() {
                Ok(UserNotificationListenerAccessStatus::Allowed) => NotificationAccess::Allowed,
                Ok(UserNotificationListenerAccessStatus::Denied) => NotificationAccess::Denied,
                Ok(UserNotificationListenerAccessStatus::Unspecified) => {
                    NotificationAccess::Unspecified
                }
                Ok(_) => NotificationAccess::Unspecified,
                Err(err) => NotificationAccess::Unsupported(err.message().to_string()),
            },
            Err(err) => NotificationAccess::Unsupported(err.message().to_string()),
        }
    }

    fn subscribe(&mut self) {
        let Some(listener) = &self.listener else {
            return;
        };
        let cb_ref = Arc::clone(&self.on_change);
        let handler =
            TypedEventHandler::<UserNotificationListener, UserNotificationChangedEventArgs>::new(
                move |_, _| {
                    if let Ok(guard) = cb_ref.lock()
                        && let Some(cb) = guard.as_ref()
                    {
                        cb();
                    }
                    Ok(())
                },
            );
        if let Ok(token) = listener.NotificationChanged(&handler) {
            self.token = Some(token);
        }
    }

    /// Fetch all current toast notifications from Windows.
    pub fn fetch_all(&self) -> Vec<NotificationItem> {
        let Some(listener) = &self.listener else {
            return Vec::new();
        };
        if !self.access.is_allowed() {
            return Vec::new();
        }
        let Ok(op) = listener.GetNotificationsAsync(NotificationKinds::Toast) else {
            return Vec::new();
        };
        let Ok(list) = op.join() else {
            return Vec::new();
        };
        let Ok(len) = list.Size() else {
            return Vec::new();
        };

        let mut items = Vec::with_capacity(len as usize);
        for i in 0..len {
            if let Ok(notif) = list.GetAt(i)
                && let Some(item) = Self::extract_item(&notif)
            {
                items.push(item);
            }
        }
        items.sort_by_key(|a| std::cmp::Reverse(a.timestamp));
        items
    }

    fn extract_item(notif: &UserNotification) -> Option<NotificationItem> {
        let id = notif.Id().ok()?;
        let timestamp = notif.CreationTime().map(|dt| dt.UniversalTime).unwrap_or(0);

        let (app_id, app_name) = match notif.AppInfo() {
            Ok(info) => {
                let id_str = info
                    .AppUserModelId()
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                let name_str = info
                    .DisplayInfo()
                    .and_then(|d| d.DisplayName())
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                (id_str, name_str)
            }
            Err(_) => (String::new(), String::new()),
        };

        let mut title = String::new();
        let mut body_parts = Vec::new();

        if let Ok(toast) = notif.Notification()
            && let Ok(visual) = toast.Visual()
            && let Ok(toast_generic) = KnownNotificationBindings::ToastGeneric()
            && let Ok(binding) = visual.GetBinding(&toast_generic)
            && let Ok(elements) = binding.GetTextElements()
            && let Ok(count) = elements.Size()
        {
            for idx in 0..count {
                if let Ok(el) = elements.GetAt(idx)
                    && let Ok(text) = el.Text()
                {
                    let s = text.to_string();
                    if !s.is_empty() {
                        if title.is_empty() {
                            title = s;
                        } else {
                            body_parts.push(s);
                        }
                    }
                }
            }
        }

        Some(NotificationItem {
            id,
            app_id,
            app_name,
            title,
            body: body_parts.join("\n"),
            timestamp,
        })
    }

    /// Dismiss a single notification by its Windows notification ID.
    pub fn dismiss(&self, id: u32) -> bool {
        let Some(listener) = &self.listener else {
            return false;
        };
        if !self.access.is_allowed() {
            return false;
        }
        listener
            .RemoveNotification(id)
            .and_then(|operation| operation.join())
            .is_ok()
    }

    /// Clear all toast notifications.
    pub fn clear_all(&self) -> bool {
        let Some(listener) = &self.listener else {
            return false;
        };
        if !self.access.is_allowed() {
            return false;
        }
        listener
            .ClearNotifications()
            .and_then(|operation| operation.join())
            .is_ok()
    }
}

impl Default for NotificationService {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for NotificationService {
    fn drop(&mut self) {
        if let (Some(listener), Some(token)) = (&self.listener, self.token.take()) {
            let _ = listener.RemoveNotificationChanged(token);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(id: u32, app_id: &str, app_name: &str, ts: i64) -> NotificationItem {
        NotificationItem {
            id,
            app_id: app_id.to_string(),
            app_name: app_name.to_string(),
            title: format!("Title {id}"),
            body: format!("Body {id}"),
            timestamp: ts,
        }
    }

    #[test]
    fn group_by_app_orders_groups_and_items_newest_first() {
        let items = vec![
            sample(1, "app.a", "App A", 100),
            sample(2, "app.b", "App B", 300),
            sample(3, "app.a", "App A", 200),
        ];
        let groups = group_by_app(&items);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].app_id, "app.b");
        assert_eq!(groups[1].app_id, "app.a");
        assert_eq!(groups[1].items[0].id, 3);
        assert_eq!(groups[1].items[1].id, 1);
    }

    #[test]
    fn access_is_allowed_only_for_allowed() {
        assert!(NotificationAccess::Allowed.is_allowed());
        assert!(!NotificationAccess::Denied.is_allowed());
        assert!(!NotificationAccess::Unspecified.is_allowed());
        assert!(!NotificationAccess::Unsupported("no package".into()).is_allowed());
    }
}
