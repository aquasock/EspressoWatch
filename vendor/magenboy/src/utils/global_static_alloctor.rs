use core::{mem::size_of, ptr::NonNull};
use alloc::alloc::{alloc_zeroed, Layout};

pub fn static_alloc<T>(t:T)->&'static mut T{
    let layout = Layout::from_size_align(size_of::<T>(), core::mem::align_of::<T>()).unwrap();
    let ptr = unsafe{alloc_zeroed(layout)} as *mut T;
    if ptr.is_null(){ core::panic!("alloc failed"); }
    unsafe{ ptr.write(t); &mut *ptr }
}

pub fn static_alloc_array<T:Default>(len:usize)->&'static mut [T]{
    let layout = Layout::from_size_align(len * size_of::<T>(), core::mem::align_of::<T>()).unwrap();
    let ptr = unsafe{alloc_zeroed(layout)} as *mut T;
    if ptr.is_null(){ core::panic!("alloc failed"); }
    let slice = unsafe{ core::slice::from_raw_parts_mut(ptr, len) };
    for x in slice.iter_mut(){ unsafe{ core::ptr::write(x, T::default()) }; }
    slice
}

pub fn static_alloc_ptr<T>(amount:usize)->NonNull<T>{
    let layout = Layout::from_size_align(amount * size_of::<T>(), core::mem::align_of::<T>()).unwrap();
    let ptr = unsafe{alloc_zeroed(layout)} as *mut T;
    if ptr.is_null(){ core::panic!("alloc failed"); }
    NonNull::new(ptr).unwrap()
}
