//! The languages of the person at this computer, as the system knows them.

/// The languages that the person has chosen for the computer, the first one first.
pub fn person_languages() -> Vec<String> {
    platform::person_languages()
}

/// The name of a language, as this computer calls it: `Spanish (Mexico)`.
pub fn language_name(tag: &str) -> Option<String> {
    platform::language_name(tag).filter(|name| !name.is_empty())
}

#[cfg(target_os = "macos")]
mod platform {
    use objc2_foundation::{NSLocale, NSString};

    pub fn person_languages() -> Vec<String> {
        let languages = NSLocale::preferredLanguages();
        languages.iter().map(|tag| tag.to_string()).collect()
    }

    pub fn language_name(tag: &str) -> Option<String> {
        let locale = NSLocale::currentLocale();
        let name = locale.localizedStringForLocaleIdentifier(&NSString::from_str(tag));
        Some(name.to_string())
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use windows::{
        System::UserProfile::GlobalizationPreferences,
        Win32::Globalization::{GetLocaleInfoEx, LOCALE_SLOCALIZEDDISPLAYNAME},
        core::HSTRING,
    };

    pub fn person_languages() -> Vec<String> {
        let languages = GlobalizationPreferences::Languages();
        let languages = languages.into_iter().flatten();
        languages.map(|tag| tag.to_string()).collect()
    }

    pub fn language_name(tag: &str) -> Option<String> {
        // Without a tag Windows names its own language.
        if tag.is_empty() || tag.contains('\0') {
            return None;
        }
        let mut name = [0; 128];
        // SAFETY: the tag is terminated, and the buffer is written up to its own length.
        let length = unsafe {
            GetLocaleInfoEx(
                &HSTRING::from(tag),
                LOCALE_SLOCALIZEDDISPLAYNAME,
                Some(&mut name),
            )
        };
        let length = usize::try_from(length).ok()?.checked_sub(1)?;
        String::from_utf16(&name[..length]).ok()
    }
}
