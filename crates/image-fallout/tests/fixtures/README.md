# Wire vectors

The FRM vector is hand encoded from the big-endian layout. It has one 2x1 indexed frame, six aliased
rotations, a negative motion delta, static direction offsets and two trailing bytes. Samples are 7 and 9.
The PAL vector gives the first two RGB entries. The test pads the table with zeros and adds a lookup-table
sentinel. Expected expanded entries are white and (255, 65, 4), with opaque alpha.
