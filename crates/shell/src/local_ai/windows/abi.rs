//! Minimal independent WinRT declarations from the public Windows App SDK
//! contract, Microsoft.WindowsAppSDK.AI 2.6.5 (metadata/Microsoft.Windows.AI.Text.winmd).
//! Package SHA-512 (NuGet x-ms-meta-sha512, base64):
//! 6NyZVN/zpTAC53C4fBwYDIVYRXiax7cqIy1OnaIC67ktFszesvbvc3Xc2nRlwK7r0fBT/lyhwj47YFRyxG8Ohw==
//!
//! The App SDK licence §3 permits redistribution of designated runtime
//! files subject to its terms. It does not expressly cover generated source
//! projections. These declarations describe the ABI only. The Microsoft
//! package, metadata, projections, and binaries are supplied separately by
//! Microsoft and are not vendored, downloaded by Cargo, or bundled here.

use std::{ffi::c_void, ptr::null_mut};

use windows::Win32::System::WinRT::RoGetActivationFactory;
use windows_core::{
    HRESULT, HSTRING, IInspectable_Vtbl, Interface, RuntimeType, Type,
    imp::{ConstBuffer, define_interface},
};
use windows_future::{IAsyncOperation, IAsyncOperationWithProgress};

type Ptr = *mut c_void;
const CLASS: &str = "Microsoft.Windows.AI.Text.LanguageModel";

define_interface!(Factory, FactoryVtbl, 0x8f18f9af_6095_553b_8d9d_6bcc98026546);
define_interface!(
    LanguageModel,
    IInspectable_Vtbl,
    0x6331c629_8c86_5bfe_8c4e_9ca5573cc14b
);
define_interface!(
    PromptLength,
    PromptLengthVtbl,
    0x653b714e_f9b3_51cb_954f_5ea58f63ab89
);
define_interface!(
    Structured,
    StructuredVtbl,
    0xe5f6b00d_a835_5170_864c_4aa810a7fd15
);
define_interface!(
    Response,
    ResponseVtbl,
    0x1cfe5f4c_897a_5692_b9ae_ccb54eda14c5
);

impl RuntimeType for LanguageModel {
    const SIGNATURE: ConstBuffer = ConstBuffer::from_slice(
        b"rc(Microsoft.Windows.AI.Text.LanguageModel;{6331c629-8c86-5bfe-8c4e-9ca5573cc14b})",
    );
}

impl RuntimeType for Response {
    const SIGNATURE: ConstBuffer = ConstBuffer::from_slice(
        b"rc(Microsoft.Windows.AI.Text.GenerateStructuredJsonResponseResult;{1cfe5f4c-897a-5692-b9ae-ccb54eda14c5})",
    );
}

#[repr(C)]
pub struct FactoryVtbl {
    base: IInspectable_Vtbl,
    get_ready_state: unsafe extern "system" fn(Ptr, *mut i32) -> HRESULT,
    _ensure_ready_async: usize,
    create_async: unsafe extern "system" fn(Ptr, *mut Ptr) -> HRESULT,
}

#[repr(C)]
pub struct PromptLengthVtbl {
    base: IInspectable_Vtbl,
    // Six GenerateResponse overloads and two GenerateEmbeddingVectors overloads.
    _preceding_methods: [usize; 8],
    get_usable_prompt_length: unsafe extern "system" fn(Ptr, Ptr, *mut u64) -> HRESULT,
}

#[repr(C)]
pub struct StructuredVtbl {
    base: IInspectable_Vtbl,
    generate: unsafe extern "system" fn(Ptr, Ptr, Ptr, *mut Ptr) -> HRESULT,
}

#[repr(C)]
pub struct ResponseVtbl {
    base: IInspectable_Vtbl,
    get_text: unsafe extern "system" fn(Ptr, *mut Ptr) -> HRESULT,
    get_status: unsafe extern "system" fn(Ptr, *mut i32) -> HRESULT,
}

impl Factory {
    pub fn activate() -> windows_core::Result<Self> {
        unsafe { RoGetActivationFactory(&HSTRING::from(CLASS)) }
    }

    pub fn ready_state(&self) -> windows_core::Result<i32> {
        let mut state = 0;
        unsafe { (self.vtable().get_ready_state)(self.as_raw(), &mut state).ok()? };
        Ok(state)
    }

    pub fn create(&self) -> windows_core::Result<IAsyncOperation<LanguageModel>> {
        let mut handle = null_mut();
        unsafe {
            (self.vtable().create_async)(self.as_raw(), &mut handle).ok()?;
            Type::from_abi(handle)
        }
    }
}

impl LanguageModel {
    pub fn usable_prompt_length(&self, prompt: &HSTRING) -> windows_core::Result<u64> {
        let model = self.cast::<PromptLength>()?;
        let mut length = 0;
        unsafe {
            (model.vtable().get_usable_prompt_length)(
                model.as_raw(),
                std::mem::transmute_copy(prompt),
                &mut length,
            )
            .ok()?;
        }
        Ok(length)
    }

    pub fn generate(
        &self,
        prompt: &HSTRING,
        schema: &HSTRING,
    ) -> windows_core::Result<IAsyncOperationWithProgress<Response, HSTRING>> {
        let model = self.cast::<Structured>()?;
        let mut handle = null_mut();
        unsafe {
            (model.vtable().generate)(
                model.as_raw(),
                std::mem::transmute_copy(prompt),
                std::mem::transmute_copy(schema),
                &mut handle,
            )
            .ok()?;
            Type::from_abi(handle)
        }
    }
}

impl Response {
    pub fn status(&self) -> windows_core::Result<i32> {
        let mut status = 0;
        unsafe { (self.vtable().get_status)(self.as_raw(), &mut status).ok()? };
        Ok(status)
    }

    pub fn text(&self) -> windows_core::Result<HSTRING> {
        let mut result = std::mem::MaybeUninit::<HSTRING>::zeroed();
        unsafe {
            (self.vtable().get_text)(self.as_raw(), result.as_mut_ptr().cast()).ok()?;
            Type::from_abi(result)
        }
    }
}
