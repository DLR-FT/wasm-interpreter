use crate::{
    core::{decoding::decoder::WasmDecoder, utils::ToUsizeExt},
    DecodingError,
};

#[derive(Copy, Clone, Debug, Hash, PartialEq, Eq)]
pub enum SectionTy {
    Custom = 0,
    Type = 1,
    Import = 2,
    Function = 3,
    Table = 4,
    Memory = 5,
    Global = 6,
    Export = 7,
    Start = 8,
    Element = 9,
    Code = 10,
    Data = 11,
    DataCount = 12,
}

impl TryFrom<u8> for SectionTy {
    type Error = DecodingError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        use SectionTy::*;
        let ty = match value {
            0 => Custom,
            1 => Type,
            2 => Import,
            3 => Function,
            4 => Table,
            5 => Memory,
            6 => Global,
            7 => Export,
            8 => Start,
            9 => Element,
            10 => Code,
            11 => Data,
            12 => DataCount,
            other => return Err(DecodingError::MalformedSectionTypeDiscriminator(other)),
        };
        Ok(ty)
    }
}

impl SectionTy {
    pub fn decode(wasm: &mut WasmDecoder) -> Result<Self, DecodingError> {
        wasm.decode_u8().and_then(Self::try_from)
    }

    pub fn peek(wasm: &WasmDecoder) -> Result<Self, DecodingError> {
        wasm.peek_u8().and_then(Self::try_from)
    }
}

pub fn maybe_decode_section<'a, 'wasm>(
    wasm: &'a mut WasmDecoder<'wasm>,
) -> Result<Option<DecodeSection<'a, 'wasm>>, DecodingError> {
    // The first byte is special: if it is EOF, there is no next section and we return `None`
    let ty = match SectionTy::decode(wasm) {
        Ok(ty) => ty,
        Err(DecodingError::Eof) => return Ok(None),
        Err(err) => return Err(err),
    };

    let size: u32 = wasm.decode_var_u32()?;

    let section_end_index = wasm
        .pc
        .checked_add(size.into_usize())
        .ok_or(DecodingError::SectionSizeMismatch)?;

    Ok(Some(DecodeSection {
        ty,
        size,
        section_end_index,
        decoder: wasm,
    }))
}

pub struct DecodeSection<'a, 'wasm> {
    ty: SectionTy,
    size: u32,
    section_end_index: usize,
    decoder: &'a mut WasmDecoder<'wasm>,
}

impl<'a, 'wasm> DecodeSection<'a, 'wasm> {
    pub fn ty(&self) -> SectionTy {
        self.ty
    }

    /// Decodes the sections contents with the given function.
    ///
    /// If a section was successfully decoded, the advanced [`WasmDecoder`] is also returned.
    pub fn decode_contents<F, T, E>(
        mut self,
        decode_contents: F,
    ) -> Result<(T, &'a mut WasmDecoder<'wasm>), E>
    where
        F: FnOnce(&mut WasmDecoder<'wasm>, usize) -> Result<T, E>,
        E: From<DecodingError>,
    {
        let t = decode_contents(&mut self.decoder, self.section_end_index)?;

        if self.decoder.pc != self.section_end_index {
            return Err(DecodingError::SectionSizeMismatch.into());
        }

        Ok((t, self.decoder))
    }
}
