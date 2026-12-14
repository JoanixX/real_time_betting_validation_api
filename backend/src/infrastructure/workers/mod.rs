pub mod bet_persister;
pub mod reconciliation_job;
pub mod settlement_worker;

use deadpool_redis::Pool;
use redis::{
    streams::{StreamId, StreamRangeReply, StreamReadOptions, StreamReadReply},
    AsyncCommands,
};
use std::time::{Duration, Instant};
use uuid::Uuid;

/// Each stream belongs exclusively to this consumer group. Reclaim abandoned
/// deliveries periodically, alternating with fresh reads even on repeated errors.
struct Consumer {
    stream: &'static str,
    group: &'static str,
    name: String,
    cursor: String,
    reclaim_at: Instant,
}

impl Consumer {
    fn new(stream: &'static str, group: &'static str) -> Self {
        Self {
            stream,
            group,
            name: Uuid::new_v4().to_string(),
            cursor: "0-0".into(),
            reclaim_at: Instant::now(),
        }
    }

    async fn next(&mut self, pool: &Pool) -> anyhow::Result<Vec<StreamId>> {
        let mut conn = pool.get().await?;
        if Instant::now() >= self.reclaim_at {
            let created: redis::RedisResult<()> = redis::cmd("XGROUP")
                .arg("CREATE")
                .arg(self.stream)
                .arg(self.group)
                .arg("0")
                .arg("MKSTREAM")
                .query_async(&mut *conn)
                .await;
            if let Err(e) = created {
                if e.code() != Some("BUSYGROUP") {
                    return Err(e.into());
                }
            }
            let (cursor, entries, _deleted): (String, StreamRangeReply, Vec<String>) =
                redis::cmd("XAUTOCLAIM")
                    .arg(self.stream)
                    .arg(self.group)
                    .arg(&self.name)
                    .arg(5000)
                    .arg(&self.cursor)
                    .arg("COUNT")
                    .arg(256)
                    .query_async(&mut *conn)
                    .await?;
            self.cursor = cursor;
            self.reclaim_at = Instant::now() + Duration::from_secs(1);
            if !entries.ids.is_empty() {
                return Ok(entries.ids);
            }
        }
        let opts = StreamReadOptions::default()
            .group(self.group, &self.name)
            .count(256)
            .block(150);
        let reply: StreamReadReply = conn.xread_options(&[self.stream], &[">"], &opts).await?;
        Ok(reply.keys.into_iter().flat_map(|k| k.ids).collect())
    }

    fn ack(&self, pipe: &mut redis::Pipeline, entry: &StreamId) {
        pipe.xack(self.stream, self.group, &[&entry.id])
            .ignore()
            .xdel(self.stream, &[&entry.id])
            .ignore();
    }

    async fn quarantine(&self, pool: &Pool, entry: &StreamId) -> anyhow::Result<()> {
        let mut conn = pool.get().await?;
        // Preserve original fields, including invalid UTF-8, before deleting.
        redis::Script::new(
            r#"
          local row = redis.call('XRANGE',KEYS[1],ARGV[2],ARGV[2])
          if #row > 0 then
            redis.call('XADD',KEYS[2],'*','source_id',ARGV[2],unpack(row[1][2]))
            redis.call('XACK',KEYS[1],ARGV[1],ARGV[2])
            redis.call('XDEL',KEYS[1],ARGV[2])
          end
          return 1
        "#,
        )
        .key(self.stream)
        .key(format!("{}:invalid", self.stream))
        .arg(self.group)
        .arg(&entry.id)
        .invoke_async::<i32>(&mut *conn)
        .await?;
        tracing::error!(
            stream = self.stream,
            id = entry.id,
            "Malformed entry quarantined"
        );
        Ok(())
    }
}
