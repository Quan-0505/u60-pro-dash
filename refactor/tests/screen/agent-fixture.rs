
#[cfg(test)]
impl Agent {
    // No worker, API client, credential reader or network. Inspect every queued request.
    pub fn m5_fixture() -> (Agent, impl FnMut() -> usize) {
        let (tx, mut cmds) = channel::channel(512);
        let (_, replies) = mpsc::channel();
        let agent = Agent {
            commands: Some(tx),
            replies,
            shared: Arc::new(Mutex::new(Snapshot::live_fixture(&[]))),
            thread: None,
            topics: Vec::new(),
        };
        (agent, move || {
            let mut count = 0;
            while let Ok(cmd) = cmds.try_recv() {
                match cmd {
                    Command::Watch(_) | Command::Cancel(_) => (),
                    Command::Call(id, req) => {
                        assert_ne!(id, 1, "legacy network polling resumed");
                        assert_eq!(req.method, Method::GET);
                        assert!(req.body.is_none());
                        count += 1;
                    }
                    _ => panic!("unexpected probe, retry, auth or mutation"),
                }
            }
            count
        })
    }

    pub fn m5_snapshot(&self, auth: bool, status: Status) {
        let mut s = self.shared.lock().unwrap();
        s.authenticated = auth;
        s.status = status;
        s.revision += 1;
    }
}
