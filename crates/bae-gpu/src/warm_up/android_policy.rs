//! Only skip speculative work. The normal pipeline caches compile on first use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Policy {
    Normal,
    PowerVr,
    Adreno,
}

impl Policy {
    pub(super) fn for_adapter(vendor: u32, name: &str) -> Self {
        let name = name.to_ascii_lowercase();
        if vendor == 0x1010 || name.contains("powervr") {
            Self::PowerVr
        } else if vendor == 0x5143 || name.contains("adreno") {
            Self::Adreno
        } else {
            Self::Normal
        }
    }

    pub(super) fn defer(self, task: &str) -> bool {
        match self {
            Self::Normal => false,
            // Pixel 10: fragment compiler fault in vkCreateGraphicsPipelines.
            Self::PowerVr => matches!(task, "compositor" | "compositor (blend modes)" | "effects"),
            // Both Adreno 640 and 650 reports end during bulk effects compilation.
            // Their compositors had already warmed up successfully.
            Self::Adreno => task == "effects",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Policy;

    #[test]
    fn reported_devices_defer_only_bulk_effects() {
        for (vendor, name) in [
            (20803, "Adreno (TM) 640"),
            (20803, "Adreno (TM) 650"),
            (0, "ADRENO"),
            (20803, ""),
        ] {
            let policy = Policy::for_adapter(vendor, name);
            assert!(policy.defer("effects"));
            for task in [
                "compositor",
                "compositor (blend modes)",
                "motion tracker",
                "font names",
            ] {
                assert!(!policy.defer(task));
            }
        }
    }

    #[test]
    fn preserve_other_adapters() {
        for policy in [
            Policy::for_adapter(0x1010, ""),
            Policy::for_adapter(0, "PowerVR D-Series"),
        ] {
            assert!(
                policy.defer("compositor")
                    && policy.defer("compositor (blend modes)")
                    && policy.defer("effects")
            );
            assert!(!policy.defer("disk preview cache"));
        }
        assert!(!Policy::for_adapter(0x13b5, "Mali").defer("effects"));
    }
}
