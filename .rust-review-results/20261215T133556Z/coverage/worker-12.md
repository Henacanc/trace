# Coverage gate — worker-12 (cluster resource-handling)

| Pass prefix | Bug class        | Outcome                                                                                              |
|-------------|------------------|------------------------------------------------------------------------------------------------------|
| RAWFD       | raw-fd-lifecycle | cleared (no `from_raw_fd`/`into_raw_fd`/`as_raw_fd`/`RawFd`/`OwnedFd`/`libc::` fd calls/`RawHandle` in src/ or app/; all I/O via std `fs::write`/`fs::rename` RAII) |
| DROPSKIP    | destructor-skip  | cleared (no `mem::forget`/`ManuallyDrop`/`process::exit`/`libc::exit`/`abort` and no `impl Drop` in src/ or app/) |
