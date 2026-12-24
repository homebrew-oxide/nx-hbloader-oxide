// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbloader Authors

//! A real handle of this process.

use hbl_core::Failure;
use nx::RawHandle;
use nx::sf::hipc::{Message, Metadata, Parsed};
use nx::sys::svc;
use nx::sys::{OwnedHandle, tls};
use nx::thread::Builder;

/// The kernel only turns the pseudo handle of the process into a real one when it copies it into
/// another handle table, so the loader sends it to itself.
pub fn own_handle() -> Result<OwnedHandle, Failure> {
    let (server, client) = svc::create_session(false, 0).map_err(|_| Failure::CreateSession)?;
    let receiver = Builder::new()
        .stack_size(0x1000)
        .priority(0x20)
        .core(Some(0))
        .create(move || receive(server))
        .map_err(|_| Failure::CreateThread)?;
    receiver.start().map_err(|_| Failure::StartThread)?;

    let mut message: Message = [0; _];
    let handles = Metadata {
        num_copy_handles: 1,
        ..Metadata::default()
    }
    .write(&mut message)
    .copy_handles;
    message[handles..handles + 4].copy_from_slice(&RawHandle::CURRENT_PROCESS.0.to_le_bytes());
    // SAFETY: the message buffer belongs to this thread, and the message contains no address.
    unsafe {
        tls::message_buffer().write(message);
        // The receiver closes the session without an answer, which counts as an error.
        let _ = svc::send_sync_request(client.raw());
    }
    receiver.join().map_err(|_| Failure::ReceiveProcess)?
}

fn receive(session: OwnedHandle) -> Result<OwnedHandle, Failure> {
    let mut message: Message = [0; _];
    Metadata::default().write(&mut message);
    // SAFETY: the message buffer belongs to this thread, and an empty message has no buffers for
    // the kernel to write to.
    let message = unsafe {
        tls::message_buffer().write(message);
        let (result, _) = svc::reply_and_receive(&[session.raw()], RawHandle::INVALID, u64::MAX);
        result.into_result().map_err(|_| Failure::ReceiveProcess)?;
        tls::message_buffer().read()
    };
    let handle = Parsed::new(&message)
        .copy_handle(0)
        .ok_or(Failure::NoProcess)?;
    // SAFETY: the kernel made this handle for this process, and nothing else knows it.
    Ok(unsafe { OwnedHandle::from_raw(handle) })
}
