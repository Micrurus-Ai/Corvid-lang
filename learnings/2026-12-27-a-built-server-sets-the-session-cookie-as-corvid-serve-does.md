# A built server signs you in over plain HTTP on your own computer

A built server you try at `http://127.0.0.1:8080` now sets its session cookie without the `Secure` mark, as `corvid serve` does. Safari returns a `Secure` cookie only over HTTPS, so on a built server signing in used to appear to do nothing there. The server says so as it starts:

```console
corvid server: this server is reached over plain HTTP on this computer, so its session cookie is not marked `Secure` (Safari returns a `Secure` cookie only over HTTPS). Behind HTTPS, set CORVID_PUBLIC_URL to the https address and the cookie is marked.
```

Deployed behind HTTPS, with `CORVID_PUBLIC_URL` set to the `https` address, or listening on an address other machines can reach, the cookie is marked `Secure` on both servers.
