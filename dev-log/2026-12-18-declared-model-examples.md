# Check local model examples without files

The book test reads all twelve examples on the local models page. The first run exposed a lowercase HTTP method and missing model and program context. The speech route now uses `POST`.

The test gives the checker the declarations that it normally gets from opened models. It fills out the abbreviated hash pins and supplies the surrounding declarations an excerpt needs. The original source still goes through parsing, name resolution, type checking and lowering. The test also changes the scorer's input width to seven and checks that the eight-value model refuses it.

All seven book tests and three model import tests passed on Windows. The examples did not run inference or load weights. Running them still requires their model files or a provider.
