//! Field tables: the byte layout of one fixed-size record, generated from the spec export by the build script.

/// A little-endian integer codec.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Int {
    /// Unsigned 8-bit.
    U8,
    /// Unsigned 16-bit.
    U16,
    /// Unsigned 32-bit.
    U32,
    /// Signed 8-bit.
    I8,
    /// Signed 16-bit.
    I16,
    /// Signed 32-bit.
    I32,
}

impl Int {
    /// Width on the wire, in bytes.
    #[must_use]
    pub const fn size(self) -> usize {
        match self {
            Self::U8 | Self::I8 => 1,
            Self::U16 | Self::I16 => 2,
            Self::U32 | Self::I32 => 4,
        }
    }

    /// The inclusive range of values the codec can store.
    #[must_use]
    pub const fn range(self) -> (i64, i64) {
        match self {
            Self::U8 => (0, 0xff),
            Self::U16 => (0, 0xffff),
            Self::U32 => (0, 0xffff_ffff),
            Self::I8 => (i8::MIN as i64, i8::MAX as i64),
            Self::I16 => (i16::MIN as i64, i16::MAX as i64),
            Self::I32 => (i32::MIN as i64, i32::MAX as i64),
        }
    }

    /// Reads the value at `offset`, or `None` when it does not fit in `bytes`.
    #[must_use]
    pub fn read(self, bytes: &[u8], offset: usize) -> Option<i64> {
        let raw = bytes.get(offset..offset.checked_add(self.size())?)?;
        Some(match (self, raw) {
            (Self::U8, &[a]) => i64::from(a),
            (Self::I8, &[a]) => i64::from(i8::from_le_bytes([a])),
            (Self::U16, &[a, b]) => i64::from(u16::from_le_bytes([a, b])),
            (Self::I16, &[a, b]) => i64::from(i16::from_le_bytes([a, b])),
            (Self::U32, &[a, b, c, d]) => i64::from(u32::from_le_bytes([a, b, c, d])),
            (Self::I32, &[a, b, c, d]) => i64::from(i32::from_le_bytes([a, b, c, d])),
            _ => return None,
        })
    }

    /// Writes `value`, truncated to the codec's width, at `offset`. The caller has range-checked it; returns
    /// `None` when the field does not fit in `bytes`.
    pub(crate) fn write(self, bytes: &mut [u8], offset: usize, value: i64) -> Option<()> {
        let size = self.size();
        let target = bytes.get_mut(offset..offset.checked_add(size)?)?;
        let le = value.to_le_bytes();
        target.copy_from_slice(le.get(..size)?);
        Some(())
    }
}

/// How a field's bytes are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// One integer.
    Int(Int),
    /// `n` raw bytes holding NUL-padded ASCII, such as an 8-byte resource reference.
    Chars(usize),
    /// A fixed number of integers of one codec.
    Array {
        /// Codec of each element.
        element: Int,
        /// Number of elements.
        count: usize,
    },
}

impl Kind {
    /// Width on the wire, in bytes.
    #[must_use]
    pub const fn size(self) -> usize {
        match self {
            Self::Int(int) => int.size(),
            Self::Chars(n) => n,
            Self::Array { element, count } => element.size() * count,
        }
    }
}

/// What a field means to an editor: user data, or structure the core maintains.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// A game value the user may edit.
    Data,
    /// The length of a section, recomputed on encode.
    DerivedCount,
    /// The byte offset of a section, recomputed on encode.
    DerivedOffset,
    /// An index into another table, recomputed on encode.
    DerivedIndex,
    /// Maintained by a structure operation (an effect range), never set directly.
    Reserved,
    /// The signature or version that identifies the format; checked by decode, never set.
    Identity,
}

/// One field of a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    /// Name as the spec declares it.
    pub name: &'static str,
    /// Byte offset from the start of the record.
    pub offset: usize,
    /// Wire codec.
    pub kind: Kind,
    /// Editable data or maintained structure.
    pub role: Role,
    /// The values a closed enum allows, sorted; `None` when the field has no enum or an open one, whose table is
    /// advisory.
    pub closed_enum: Option<&'static [i64]>,
    /// The inclusive bounds the spec declares, narrower than the codec's; a closed enum takes precedence.
    pub domain: Option<(i64, i64)>,
    /// For a slot holding packed parts, the bits the parts cover; the canonical encoding writes the rest as zero.
    pub packed_mask: Option<i64>,
    /// A named part of an integer slot: its bit offset and width. Other bits remain unchanged on edit.
    pub bit_range: Option<(u32, u32)>,
}

/// A fixed-size record: the header, one ability, one effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Struct {
    /// Name as the spec export names it.
    pub name: &'static str,
    /// Record size in bytes.
    pub size: usize,
    /// Fields in wire order.
    pub fields: &'static [Field],
}

impl Struct {
    /// The field called `name`.
    #[must_use]
    pub fn field(&self, name: &str) -> Option<&'static Field> {
        self.fields.iter().find(|field| field.name == name)
    }
}
