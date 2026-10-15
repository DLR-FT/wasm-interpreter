use crate::{core::decoding::decoder::WasmDecoder, DecodingError};

#[derive(Debug, Clone)]
pub struct CustomSection<'wasm> {
    pub name: &'wasm str,
    pub contents: &'wasm [u8],
}

impl<'wasm> CustomSection<'wasm> {
    pub(crate) fn decode(
        wasm: &mut WasmDecoder<'wasm>,
        section_end_index: usize,
    ) -> Result<CustomSection<'wasm>, DecodingError> {
        // customsec ::= section_0(custom)
        // custom ::= name byte*
        // name ::= b*:vec(byte) => name (if utf8(name) = b*)
        // vec(B) ::= n:u32 (x:B)^n => x^n
        let name = wasm.decode_name()?;

        let section_start_index = wasm.pc;

        let contents = wasm
            .full_wasm_binary
            .get(section_start_index..section_end_index)
            .ok_or(DecodingError::SectionSizeMismatch)?;

        let section_len = section_end_index
            .checked_sub(section_start_index)
            .expect("section start <= section end always");

        wasm.skip(section_len)?;

        Ok(CustomSection { name, contents })
    }
}
