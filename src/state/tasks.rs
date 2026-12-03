#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TaskStatus {
    Running,
    Done,
    Failed,
}

#[derive(Debug, Clone)]
pub(crate) struct TaskRecord {
    pub id: u64,
    pub label: String,
    pub status: TaskStatus,
    pub detail: Option<String>,
}

pub(crate) struct TaskRegistry {
    pub tasks: Vec<TaskRecord>,
    next_id: u64,
}

impl Default for TaskRegistry {
    fn default() -> Self {
        Self {
            tasks: Vec::new(),
            next_id: 1,
        }
    }
}

impl TaskRegistry {
    pub(crate) fn record(
        &mut self,
        label: impl Into<String>,
        status: TaskStatus,
        detail: Option<String>,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.tasks.insert(
            0,
            TaskRecord {
                id,
                label: label.into(),
                status,
                detail,
            },
        );
        if self.tasks.len() > 40 {
            self.tasks.truncate(40);
        }
        id
    }

    pub(crate) fn finish(&mut self, task_id: u64, ok: bool, detail: Option<String>) {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == task_id) {
            t.status = if ok { TaskStatus::Done } else { TaskStatus::Failed };
            t.detail = detail;
        }
    }
}
