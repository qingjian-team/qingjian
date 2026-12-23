//! [`Command`]：叫主动同步的线程做的事。

pub(super) enum Command {
    SyncAll,

    SyncPeer(String),

    /// 从这台收到了新内容，转给其余已配对的设备。
    Forward(String),
}
