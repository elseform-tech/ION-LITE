//! Keep a single owner of the profile locks. Only an explicit debug Lab can
//! route admission, completion and settings through the v5 consent checks.
use ion_storage::v3::desktop_profile::Profile;
#[cfg(debug_assertions)]
use ion_storage::v3::hybrid::learning::Session;
#[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
use serde_json::Value;

pub enum Lab {
    Standard(Profile),
    #[cfg(debug_assertions)]
    Hybrid(Box<Session>),
}

impl std::ops::Deref for Lab {
    type Target = Profile;
    fn deref(&self) -> &Profile {
        match self {
            Self::Standard(p) => p,
            #[cfg(debug_assertions)]
            Self::Hybrid(s) => s.profile(),
        }
    }
}
impl std::ops::DerefMut for Lab {
    fn deref_mut(&mut self) -> &mut Profile {
        match self {
            Self::Standard(p) => p,
            #[cfg(debug_assertions)]
            Self::Hybrid(s) => s.profile_mut(),
        }
    }
}

#[cfg(any(debug_assertions, all(unix, feature = "v3-package")))]
impl Lab {
    pub fn admit_task(
        &mut self,
        data: &Value,
        task: Option<&Value>,
        _scope: &str,
    ) -> Result<Option<String>, String> {
        #[cfg(debug_assertions)]
        if let Self::Hybrid(s) = self {
            return s.submit(data, task, _scope);
        }
        self.submit(data, task)
    }
    pub fn complete_task(&mut self, t: &Value, now: i64, _scope: &str) -> Result<bool, String> {
        #[cfg(debug_assertions)]
        if let Self::Hybrid(s) = self {
            return s.terminal(t, now, _scope);
        }
        self.terminal(t, now)
    }
    pub fn retry_task(
        &mut self,
        project: &str,
        task: &str,
        t: &Value,
        _scope: &str,
    ) -> Result<bool, String> {
        #[cfg(debug_assertions)]
        if let Self::Hybrid(s) = self {
            return s.retry_terminal(project, task, t, _scope);
        }
        self.retry_terminal(project, task, t)
    }
}
