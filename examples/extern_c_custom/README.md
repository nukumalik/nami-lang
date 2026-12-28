# Custom C Library FFI Example

Build the static library and run the Nami program:

```bash
cd examples/extern_c_custom
cc -O2 -std=c11 -c nami_custom_ext.c -o nami_custom_ext.o
ar rcs libnami_custom_ext.a nami_custom_ext.o
nami run main.nm -I . -L .
```
