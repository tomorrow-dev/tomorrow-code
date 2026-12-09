# tmrw-sdk

Python client of the HTTP API of [tmrw](https://github.com/tomorrow-dev/tomorrow-code) (`/api/v1`), without dependencies.
Pre-release: the API can still change between alpha versions.

```python
from tmrw_sdk import create_tmrw

tmrw = create_tmrw()  # starts `tmrw daemon run` unless one answers
print(tmrw.client.health())
tmrw.close()
```

Needs the `tmrw` binary on the `PATH` and Python 3.9 or later. Licence: FSL-1.1-ALv2.
