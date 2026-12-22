# A built server makes, lists and revokes a person's grants

A program whose `identity` block declares `delegation: up_to` now serves its grant routes from a built server as well as from `corvid serve`. A signed-in person can do three things:

- grant an assistant some of their actions with `POST /__delegations`, and get the token once;
- list their grants with `GET /__delegations`;
- revoke one with `DELETE /__delegations/<id>`.

Every answer and every refusal is the same on both servers, and a token made on either works on both. Before, a grant could be made only under `corvid serve`.
