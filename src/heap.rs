/// Hand the heap's free pages back to the kernel after a large one-off
/// allocation (an image decode): glibc keeps them otherwise, and the
/// compositor's RSS stays at the peak for the whole session. musl returns
/// them by itself.
pub fn trim_heap() {
    #[cfg(target_env = "gnu")]
    // SAFETY: malloc_trim only walks glibc's own arenas; it takes no
    // pointers and is safe to call at any time.
    unsafe {
        libc::malloc_trim(0);
    }
}
