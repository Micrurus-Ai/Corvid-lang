use clap::Subcommand;
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum ReviewQueueCommand {
    /// List human-review queue records from a JSONL input file.
    ///
    /// Each line of the file is one item that waits for a person, as JSON.
    ///
    /// `--rank=cost-of-being-wrong` puts the records whose mistakes cost
    /// most first, by their `cost_of_being_wrong`.
    List {
        /// The file, one record as JSON on each line. Pass
        /// `-` to read from stdin.
        #[arg(long, value_name = "PATH")]
        records: PathBuf,
        /// Optional ranking. Today only `cost-of-being-wrong` is
        /// supported; without `--rank`, records render in input order.
        #[arg(long, value_name = "POLICY")]
        rank: Option<String>,
        /// Only show records whose `status` matches (e.g. `pending`).
        #[arg(long, value_name = "STATUS")]
        status: Option<String>,
        /// Emit the (optionally ranked) list as JSON instead of a
        /// human-readable table.
        #[arg(long)]
        json: bool,
    },
}
