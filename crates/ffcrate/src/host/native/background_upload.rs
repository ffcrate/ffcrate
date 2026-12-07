#[cfg(target_vendor = "apple")]
use crate::system::{Reply, Status, wire};
use ffcrate_transfer::upload::{
    BackgroundCommand, BackgroundStatus, BackgroundTransport, BackgroundUpload,
};
#[cfg(target_vendor = "apple")]
use std::ffi::c_void;
use std::io;

pub(super) struct SystemUploads;

#[cfg(windows)]
impl BackgroundTransport for SystemUploads {
    fn supports(&self, protocol: ffcrate_transfer::upload::BackgroundProtocol) -> bool {
        protocol == ffcrate_transfer::upload::BackgroundProtocol::Bits
    }

    fn apply(
        &self,
        job: &BackgroundUpload<'_>,
        command: BackgroundCommand,
    ) -> io::Result<BackgroundStatus> {
        super::super::native::background_upload(job, command)
    }

    fn acknowledge(&self, job: &BackgroundUpload<'_>) -> io::Result<()> {
        super::super::native::acknowledge_upload(job)
    }
}

#[cfg(target_vendor = "apple")]
impl BackgroundTransport for SystemUploads {
    fn apply(
        &self,
        job: &BackgroundUpload<'_>,
        command: BackgroundCommand,
    ) -> io::Result<BackgroundStatus> {
        unsafe extern "C" {
            fn ff_apple_background_upload(
                packet: *const u8,
                len: usize,
                target: *mut c_void,
                receive: extern "C" fn(*mut c_void, *const u8, usize),
            ) -> bool;
        }
        extern "C" fn receive(target: *mut c_void, bytes: *const u8, len: usize) {
            if len > 0 && !bytes.is_null() && len <= crate::system::MAX_PACKET_BYTES {
                unsafe { &mut *target.cast::<Vec<u8>>() }
                    .extend_from_slice(unsafe { std::slice::from_raw_parts(bytes, len) });
            }
        }
        let verb = match command {
            BackgroundCommand::Inspect => "inspect",
            BackgroundCommand::Ensure => "ensure",
            BackgroundCommand::Pause => "pause",
            BackgroundCommand::Cancel => "cancel",
        };
        let stage = job
            .stage
            .to_str()
            .ok_or_else(|| io::Error::other("Invalid upload staging path"))?;
        let key = wire::packet(
            verb,
            &[
                job.token.clone(),
                job.url.into(),
                stage.into(),
                job.total.to_string(),
                job.confirmed.to_string(),
                job.chunk.to_string(),
            ],
        );
        let mut bytes = Vec::<u8>::new();
        if !unsafe {
            ff_apple_background_upload(
                key.as_ptr(),
                key.len(),
                (&mut bytes as *mut Vec<u8>).cast(),
                receive,
            )
        } {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Background upload did not answer",
            ));
        }
        let reply = std::str::from_utf8(&bytes)
            .ok()
            .and_then(Reply::decode)
            .ok_or_else(|| io::Error::other("Invalid background upload response"))?;
        if reply.status != Status::Ready {
            return Err(io::Error::other(
                reply.message().unwrap_or("Background upload failed"),
            ));
        }
        match reply.fields() {
            [state] if state == "missing" => Ok(BackgroundStatus::Missing),
            [state] if state == "complete" => Ok(BackgroundStatus::Complete),
            [state, offset] if state == "pending" => Ok(BackgroundStatus::Pending(
                offset.parse().map_err(io::Error::other)?,
            )),
            [state, offset, message] if state == "failed" => Ok(BackgroundStatus::Failed(
                offset.parse().map_err(io::Error::other)?,
                message.clone(),
            )),
            _ => Err(io::Error::other("Invalid background upload state")),
        }
    }
}

#[cfg(target_os = "android")]
impl BackgroundTransport for SystemUploads {
    fn apply(
        &self,
        job: &BackgroundUpload<'_>,
        command: BackgroundCommand,
    ) -> io::Result<BackgroundStatus> {
        use ffcrate_android_bridge as bridge;
        let verb = match command {
            BackgroundCommand::Inspect => "inspect",
            BackgroundCommand::Ensure => "ensure",
            BackgroundCommand::Pause => "pause",
            BackgroundCommand::Cancel => "cancel",
        };
        let stage = job
            .stage
            .to_str()
            .ok_or_else(|| io::Error::other("Invalid upload staging path"))?;
        let mut request = Vec::new();
        for field in [verb, &job.token, job.url, stage] {
            bridge::string(&mut request, field);
        }
        request.extend_from_slice(&job.total.to_be_bytes());
        request.extend_from_slice(&job.confirmed.to_be_bytes());
        request.extend_from_slice(&job.chunk.to_be_bytes());
        let reply = bridge::call(13, &request).map_err(io::Error::other)?;
        let mut reader = bridge::Reader::new(&reply);
        let offset = |reader: &mut bridge::Reader<'_>| {
            reader
                .string()
                .map_err(io::Error::other)?
                .parse::<u64>()
                .map_err(io::Error::other)
        };
        match reader.string().map_err(io::Error::other)?.as_str() {
            "missing" => Ok(BackgroundStatus::Missing),
            "complete" => Ok(BackgroundStatus::Complete),
            "pending" => Ok(BackgroundStatus::Pending(offset(&mut reader)?)),
            "failed" => Ok(BackgroundStatus::Failed(
                offset(&mut reader)?,
                reader.string().map_err(io::Error::other)?.to_owned(),
            )),
            _ => Err(io::Error::other("Invalid JobScheduler upload state")),
        }
    }
}
