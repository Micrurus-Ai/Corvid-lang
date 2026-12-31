# A new queue's first job makes its own write

You can delete a durable queue's file and keep the database its jobs write to, or have several queues write to one database. Each queue has an identity of its own, so a job is never answered with the write of another queue's job that has the same number.
