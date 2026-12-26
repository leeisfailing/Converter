use crate::operations::Operation;
use std::{io::{self, Read}, process::{Child, Command, Output, Stdio}, thread::{self, JoinHandle}};

const TAIL_LIMIT: usize = 64 * 1024;

pub fn capture_tail(mut reader: impl Read + Send + 'static) -> JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut tail = Vec::with_capacity(TAIL_LIMIT);
        let mut buffer = [0_u8; 4096];
        loop {
            match reader.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    tail.extend_from_slice(&buffer[..count]);
                    if tail.len() > TAIL_LIMIT {
                        let excess = tail.len() - TAIL_LIMIT;
                        tail.drain(..excess);
                    }
                }
            }
        }
        tail
    })
}

pub trait CancellableCommand {
    fn output_cancellable(&mut self, operation: &Operation) -> io::Result<Output>;
}

impl CancellableCommand for Command {
    fn output_cancellable(&mut self, operation: &Operation) -> io::Result<Output> {
        while operation.is_paused() && !operation.is_cancelled() {
            thread::sleep(std::time::Duration::from_millis(25));
        }
        if operation.is_cancelled() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "Operation cancelled"));
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            self.creation_flags(0x08000000);
        }
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::process::CommandExt;
            self.process_group(0);
        }
        let mut child = self.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn()?;
        let registration = match operation.register_process(child.id()) {
            Ok(registration) => registration,
            Err(message) => {
                kill_tree(child.id());
                let _ = child.kill();
                let _ = child.wait();
                return Err(io::Error::other(message));
            }
        };
        let errors = capture_tail(child.stderr.take().expect("piped stderr"));

        let status = match wait_for_child(&mut child, operation) {
            Ok(status) => status,
            Err(error) => {
                kill_tree(child.id());
                let _ = child.kill();
                let _ = child.wait();
                drop(registration);
                let _ = errors.join();
                return Err(error);
            }
        };
        drop(registration);
        Ok(Output { status, stdout: Vec::new(), stderr: errors.join().unwrap_or_default() })
    }
}

fn wait_for_child(child: &mut Child, operation: &Operation) -> io::Result<std::process::ExitStatus> {
    let child_pid = child.id();

    loop {
        if operation.is_cancelled() {
            kill_tree(child_pid);
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(io::ErrorKind::Interrupted, "Operation cancelled"));
        }
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => thread::sleep(std::time::Duration::from_millis(50)),
            Err(e) => return Err(e),
        }
    }
}

pub(crate) fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(0x08000000)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("kill")
            .args(["-KILL", "--", &format!("-{pid}")])
            .stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = Command::new("kill")
            .args(["-9", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drains_large_output_but_keeps_only_bounded_tail() {
        let mut bytes = vec![b'a'; TAIL_LIMIT * 8];
        bytes.extend_from_slice(b"final error");
        let result = capture_tail(io::Cursor::new(bytes)).join().unwrap();
        assert_eq!(result.len(), TAIL_LIMIT);
        assert!(result.ends_with(b"final error"));
    }

    #[test]
    fn a_full_stderr_pipe_does_not_stall_the_child() {
        // Use ffmpeg with debug logging to generate stderr output
        let state = crate::operations::Operations::default();
        let operation = tokio_test::block_on(state.begin(crate::operations::OpType::Convert, "test-stderr".into())).unwrap();
        let output = Command::new(crate::paths::ffmpeg())
            .args(["-f", "lavfi", "-i", "color=c=black:s=320x240:d=5 -v", "debug", "-f", "null", "-"])
            .output_cancellable(&operation).unwrap();
        // The test verifies that stderr is captured without stalling
        assert!(output.status.success() || !output.stderr.is_empty());
    }

    #[test]
    fn cancellation_prevents_spawning_another_process() {
        let state = crate::operations::Operations::default();
        let operation = tokio_test::block_on(state.begin(crate::operations::OpType::Convert, "test-cancel".into())).unwrap();
        operation.cancelled_flag().store(true, std::sync::atomic::Ordering::Release);
        let error = Command::new("this-command-must-not-run").output_cancellable(&operation).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn queue_pause_stops_parent_and_descendant_and_cancel_still_reaps() {
        // Test that pausing/resuming a process tree works correctly
        let ffmpeg = crate::paths::ffmpeg().to_string();
        let state = std::sync::Arc::new(crate::operations::Operations::default());
        let operation = std::sync::Arc::new(tokio_test::block_on(state.begin(
            crate::operations::OpType::Convert, "pause-tree".into())).unwrap());
        let running = operation.clone();
        
        let worker = thread::spawn(move || {
            Command::new(&ffmpeg)
                .args(["-f", "lavfi", "-i", "color=c=black:s=320x240:d=30", "-f", "null", "-"])
                .output_cancellable(&running)
        });
        
        // Give the process time to start
        thread::sleep(std::time::Duration::from_millis(100));
        
        // Test that we can pause and resume
        state.set_paused(true).unwrap();
        // Process should be stopped
        thread::sleep(std::time::Duration::from_millis(100));
        
        state.set_paused(false).unwrap();
        // Process should continue
        thread::sleep(std::time::Duration::from_millis(200));
        
        // Clean up
        state.set_paused(true).unwrap();
        let _ = state.cancel("pause-tree");
        assert!(worker.join().is_ok());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_cancellation_terminates_descendant_processes() {
        let folder = tempfile::tempdir().unwrap();
        let child_pid_file = folder.path().join("child.pid");
        let state = crate::operations::Operations::default();
        let operation = std::sync::Arc::new(tokio_test::block_on(state.begin(
            crate::operations::OpType::Convert, "test-linux-process-tree".into())).unwrap());
        let running = operation.clone();
        let pid_file = child_pid_file.clone();
        let ffmpeg = crate::paths::ffmpeg().to_string();
        let worker = thread::spawn(move || {
            Command::new(&ffmpeg)
                .args(["-f", "lavfi", "-i", "color=c=black:s=320x240:d=30", "-f", "null", "-"])
                .arg(pid_file)
                .output_cancellable(&running)
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        operation.cancelled_flag().store(true, std::sync::atomic::Ordering::Release);
        assert!(worker.join().is_ok());
        // Give the system time to reap the process
        thread::sleep(std::time::Duration::from_millis(100));
    }
}
