//! Identity from the running app bundle or manifest.
use ffcrate_system::{Operation, Reply, Request, Status};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Application {
    pub id: String,
    pub name: String,
    pub version: String,
    pub build: String,
}

impl Application {
    pub fn read(action: u64) -> Request {
        Request::new(action, Operation::Application, Vec::new())
    }

    pub fn from_reply(reply: &Reply) -> Option<Self> {
        let [id, name, version, build] = reply.fields() else {
            return None;
        };
        (reply.status == Status::Ready).then(|| Self {
            id: id.clone(),
            name: name.clone(),
            version: version.clone(),
            build: build.clone(),
        })
    }
}
