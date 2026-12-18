//! Network and cache policy for the settings probe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Everything,
    Cache,
    Empty,
    Both,
    Explorer,
    Icons,
    RefreshSite,
    CachedSite,
}

impl Action {
    pub fn listary_port(self) -> Option<u16> {
        (self == Self::Both).then_some(provider_icon::providers::DEFAULT_PORT)
    }

    /// A cache miss is a valid lookup. An explicit refresh must supply pixels.
    #[must_use]
    pub fn update_site<T>(self, site: &mut Option<T>, fetch: impl FnOnce() -> Option<T>) -> bool {
        if self != Self::RefreshSite {
            return true;
        }
        *site = fetch();
        site.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::Action::*;

    #[test]
    fn local_checks_never_fetch_a_site_or_select_listary() {
        for action in [Everything, Empty, Cache, Icons, CachedSite, Explorer] {
            assert_eq!(action.listary_port(), None);
            let mut site: Option<u8> = None;
            assert!(action.update_site(&mut site, || panic!()));
            assert!(site.is_none());
        }
        assert_eq!(Both.listary_port(), Some(38431));
    }

    #[test]
    fn explicit_refresh_cache_read_and_failure_fallback() {
        let mut site = None;
        assert!(RefreshSite.update_site(&mut site, || Some(1)));
        assert!(CachedSite.update_site(&mut site, || panic!()));
        assert_eq!(site, Some(1));
        assert!(!RefreshSite.update_site(&mut site, || None));
        assert_eq!(site, None);
    }
}
