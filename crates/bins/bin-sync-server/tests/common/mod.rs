//! The fixed Clock the Sync Server's test binaries share (`always_on_hub`, `auth_flow` and
//! `push_pull_sync` each compile this module), so none of them reads the real time.

/// The instant every Clock in these tests reads: fixed, so no part of the test reads the real
/// time, and after it, since the auth interceptor's access-token expiry check still reads the
/// real time through `jsonwebtoken`.
pub fn test_now() -> lib_core::Timestamp {
    lib_core::Timestamp::at(
        lib_core::Date::ymd(2100, 1, 1),
        lib_core::TimeOfDay::MIDNIGHT,
    )
}

/// A Clock that always reads [`test_now`], in UTC.
pub fn test_clock() -> lib_core::Clock {
    lib_core::Clock::east_of_utc(test_now, 0)
}
