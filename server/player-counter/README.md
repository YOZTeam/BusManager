# Bus Manager players counter

A tiny Node.js service (no dependencies, Node 18 or newer) that counts how many people are playing right now.
The game sends an anonymous heartbeat every 2 minutes; the website shows the number.

* `POST /ping` with `{"id": "<16-64 hex characters>"}`: the id is random and made at every game start. Nothing else is sent or stored
  (no IP address, no name). A player counts as online for 5 minutes after the last heartbeat.
* `POST /bye` with the same body: removes the player when the game closes.
* `GET /count` returns `{"online": 3, "peak": 7}` (the peak since the service started).

```sh
cd server/player-counter
npm test
PORT=26100 ALLOW_ORIGIN=https://busmanager.yoz-team.online node server.js
```

Host it behind HTTPS (for example a reverse proxy on `counter.busmanager.yoz-team.online`). Then:

* the website reads the address from `COUNTER_URL` at the top of the script in `docs/index.html`,
* the game uses `https://counter.busmanager.yoz-team.online` by default; set the environment variable `BUSMANAGER_COUNTER_URL`
  to use another address, or an empty value to turn the report off.

Players can switch the report off in the game: Options, "Share that I am playing".

The service listens on port **26100** by default (change it with the `PORT` environment variable). Open that port in your
firewall, or point your reverse proxy at it.
