use std::ptr::{null, null_mut};
use windows_sys::{
    Win32::{Foundation::*, System::Threading::*, UI::WindowsAndMessaging::*},
    core::{PCWSTR, w},
};

pub struct Instance(HANDLE);

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}

#[derive(Debug, PartialEq)]
enum Failure {
    Duplicate,
    Unavailable,
}

fn acquire(name: PCWSTR, timeout: u32) -> Result<Instance, Failure> {
    unsafe {
        let mutex = CreateMutexExW(
            null(),
            name,
            0,
            SYNCHRONIZATION_SYNCHRONIZE | MUTEX_MODIFY_STATE,
        );
        if mutex.is_null() {
            // A higher-integrity instance may allow only synchronization access.
            if GetLastError() == ERROR_ACCESS_DENIED {
                let probe = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name);
                if !probe.is_null() {
                    CloseHandle(probe);
                    return Err(Failure::Duplicate);
                }
            }
            return Err(Failure::Unavailable);
        }
        match WaitForSingleObject(mutex, timeout) {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Instance(mutex)),
            other => {
                CloseHandle(mutex);
                Err(if other == WAIT_TIMEOUT {
                    Failure::Duplicate
                } else {
                    Failure::Unavailable
                })
            }
        }
    }
}

// Reserve the session before creating any controls, hooks, or notification icons.
// A UAC-approved replacement must also acquire the lock after the old UI exits.
pub fn enter(handoff: bool) -> Option<Instance> {
    let name = w!("Local\\WindowSnapRust.1be39a0b-8525-4d86-85b4-45f27ebd0322");
    let failure = match acquire(name, if handoff { 8000 } else { 0 }) {
        Ok(instance) => return Some(instance),
        Err(reason) => reason,
    };
    let (title, message) = match failure {
        Failure::Duplicate if crate::ui::duplicate_warning() => return None,
        Failure::Duplicate => (
            w!("창맞춤 · 중복 실행"),
            w!(
                "창맞춤이 이미 실행 중입니다.\n\n확인을 누르면 방금 실행한 프로그램만 종료됩니다.\n기존 창맞춤은 계속 실행됩니다."
            ),
        ),
        Failure::Unavailable => (
            w!("창맞춤 · 실행 오류"),
            w!("기존 창맞춤의 실행 여부를 확인할 수 없어 새 실행을 중단합니다."),
        ),
    };
    unsafe {
        MessageBoxW(
            null_mut(),
            message,
            title,
            MB_OK | MB_ICONWARNING | MB_SETFOREGROUND,
        );
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_owner_is_rejected_and_can_retry_after_release() {
        let name = format!("Local\\WindowSnapRust.Test.{}", std::process::id());
        let owner = acquire(crate::wide(&name).as_ptr(), 0).unwrap();
        std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    assert!(matches!(
                        acquire(crate::wide(&name).as_ptr(), 0),
                        Err(Failure::Duplicate)
                    ));
                })
                .join()
                .unwrap();
        });
        drop(owner);
        assert!(acquire(crate::wide(&name).as_ptr(), 0).is_ok());
    }

    #[test]
    fn a_handoff_waits_for_the_existing_owner() {
        let name = format!("Local\\WindowSnapRust.Handoff.{}", std::process::id());
        let owner = acquire(crate::wide(&name).as_ptr(), 0).unwrap();
        std::thread::scope(|scope| {
            let (ready, wait) = std::sync::mpsc::channel();
            let next = scope.spawn(move || {
                assert!(matches!(
                    acquire(crate::wide(&name).as_ptr(), 0),
                    Err(Failure::Duplicate)
                ));
                ready.send(()).unwrap();
                assert!(acquire(crate::wide(&name).as_ptr(), 2000).is_ok());
            });
            wait.recv_timeout(std::time::Duration::from_secs(2))
                .unwrap();
            drop(owner);
            next.join().unwrap();
        });
    }
}
