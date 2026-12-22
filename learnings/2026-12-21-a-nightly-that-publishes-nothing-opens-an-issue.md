# A nightly that publishes nothing is reported

When the scheduled nightly build fails, an issue titled "The nightly release build is failing" is opened, and it is closed when a nightly publishes again. A build that ended with nothing published on a day `main` moved now counts as failed too, such as one whose macOS leg was never given a machine. Before, that build was not reported.
