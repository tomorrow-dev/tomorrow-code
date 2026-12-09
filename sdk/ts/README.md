# @tomorrow-dev/sdk

Typed client of the HTTP API of [tmrw](https://github.com/tomorrow-dev/tomorrow-code) (`/api/v1`), generated from its OpenAPI contract.
Pre-release: the API can still change between alpha versions.

```ts
import { createTmrw } from "@tomorrow-dev/sdk"

const { client, close } = await createTmrw() // starts `tmrw daemon run` unless one answers
console.log(await client.health())
close()
```

Needs the `tmrw` binary on the `PATH` (or `bin`) and Node 20 or later. Licence: FSL-1.1-ALv2.
