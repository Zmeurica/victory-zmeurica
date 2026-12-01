//! Can the card, through Vulkan on Windows, show memory of the PC's that two
//! CPU views share (a section, as xmem makes the title's physical pages),
//! scattered into a 16 GB sparse buffer, as the console's tile mappings do?

use ash::vk;
use std::ffi::CStr;
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::System::Memory as mem;

const K: u64 = 64 << 10;
const PAGES: u64 = 8;

fn main() {
    unsafe { run() }
}

unsafe fn run() {
    let entry = unsafe { ash::Entry::load() }.expect("vulkan-1.dll");
    let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_3);
    let instance = unsafe { entry.create_instance(&vk::InstanceCreateInfo::default().application_info(&app), None) }.expect("instance");
    let pds = unsafe { instance.enumerate_physical_devices() }.unwrap();
    let (pd, name) = pds
        .iter()
        .map(|&pd| {
            let p = unsafe { instance.get_physical_device_properties(pd) };
            (pd, unsafe { CStr::from_ptr(p.device_name.as_ptr()) }.to_string_lossy().into_owned(), p.device_type)
        })
        .find(|(_, _, t)| *t == vk::PhysicalDeviceType::DISCRETE_GPU)
        .map(|(pd, n, _)| (pd, n))
        .expect("a discrete card");
    let props = unsafe { instance.get_physical_device_properties(pd) };
    println!("card: {name}, driver version {:#x}, Vulkan {}.{}", props.driver_version, vk::api_version_major(props.api_version), vk::api_version_minor(props.api_version));
    let exts: Vec<String> = unsafe { instance.enumerate_device_extension_properties(pd) }
        .unwrap()
        .iter()
        .map(|e| unsafe { CStr::from_ptr(e.extension_name.as_ptr()) }.to_string_lossy().into_owned())
        .collect();
    for want in ["VK_EXT_external_memory_host", "VK_KHR_external_memory_win32", "VK_KHR_buffer_device_address"] {
        println!("  {want}: {}", exts.iter().any(|e| e == want));
    }
    let feats = unsafe { instance.get_physical_device_features(pd) };
    println!("  sparseBinding {}, sparseResidencyBuffer {}", feats.sparse_binding, feats.sparse_residency_buffer);
    let mut host_props = vk::PhysicalDeviceExternalMemoryHostPropertiesEXT::default();
    let mut p2 = vk::PhysicalDeviceProperties2::default().push_next(&mut host_props);
    unsafe { instance.get_physical_device_properties2(pd, &mut p2) };
    println!("  minImportedHostPointerAlignment {:#x}", host_props.min_imported_host_pointer_alignment);
    println!("  sparseAddressSpaceSize {:#x}", props.limits.sparse_address_space_size);

    let qfs = unsafe { instance.get_physical_device_queue_family_properties(pd) };
    let qf = qfs
        .iter()
        .position(|q| q.queue_flags.contains(vk::QueueFlags::GRAPHICS | vk::QueueFlags::SPARSE_BINDING))
        .expect("a graphics queue with sparse binding") as u32;
    let prio = [1.0f32];
    let qci = [vk::DeviceQueueCreateInfo::default().queue_family_index(qf).queue_priorities(&prio)];
    let ext_names = [ash::ext::external_memory_host::NAME.as_ptr()];
    let enabled = vk::PhysicalDeviceFeatures::default().sparse_binding(true).sparse_residency_buffer(true);
    let device = unsafe {
        instance.create_device(pd, &vk::DeviceCreateInfo::default().queue_create_infos(&qci).enabled_extension_names(&ext_names).enabled_features(&enabled), None)
    }
    .expect("device with sparse binding and host memory import");
    let queue = unsafe { device.get_device_queue(qf, 0) };
    let host_ext = ash::ext::external_memory_host::Device::new(&instance, &device);
    let mem_props = unsafe { instance.get_physical_device_memory_properties(pd) };

    // A section of PAGES pages and two views of it, as xmem shows the
    // title's physical pages at two addresses.
    let section = unsafe { mem::CreateFileMappingW(INVALID_HANDLE_VALUE, std::ptr::null(), mem::PAGE_READWRITE | mem::SEC_COMMIT, 0, (PAGES * K) as u32, std::ptr::null()) };
    assert!(!section.is_null());
    let a = unsafe { mem::MapViewOfFile(section, mem::FILE_MAP_ALL_ACCESS, 0, 0, (PAGES * K) as usize) }.Value as *mut u8;
    let b = unsafe { mem::MapViewOfFile(section, mem::FILE_MAP_ALL_ACCESS, 0, 0, (PAGES * K) as usize) }.Value as *mut u8;
    assert!(!a.is_null() && !b.is_null());
    for p in 0..PAGES as usize {
        for i in 0..K as usize {
            unsafe { *a.add(p * K as usize + i) = ((p * 37 + i) % 251) as u8 };
        }
    }
    println!("section views at {:#x} and {:#x}", a as usize, b as usize);

    // Import view A as device memory.
    let mut hp = vk::MemoryHostPointerPropertiesEXT::default();
    let r = unsafe {
        (host_ext.fp().get_memory_host_pointer_properties_ext)(
            device.handle(),
            vk::ExternalMemoryHandleTypeFlags::HOST_ALLOCATION_EXT,
            a.cast(),
            &mut hp,
        )
    };
    println!("host pointer of a section view: {r:?}, memory types {:#b}", hp.memory_type_bits);
    let mut handle_type = vk::ExternalMemoryHandleTypeFlags::HOST_ALLOCATION_EXT;
    if r != vk::Result::SUCCESS || hp.memory_type_bits == 0 {
        let r2 = unsafe {
            (host_ext.fp().get_memory_host_pointer_properties_ext)(device.handle(), vk::ExternalMemoryHandleTypeFlags::HOST_MAPPED_FOREIGN_MEMORY_EXT, a.cast(), &mut hp)
        };
        println!("as host-mapped foreign memory: {r2:?}, memory types {:#b}", hp.memory_type_bits);
        handle_type = vk::ExternalMemoryHandleTypeFlags::HOST_MAPPED_FOREIGN_MEMORY_EXT;
        if r2 != vk::Result::SUCCESS || hp.memory_type_bits == 0 {
            println!("RESULT: a section view cannot be imported");
            return;
        }
    }

    // The sparse buffer: 16 GB, as the title's tiled space.
    let space = 16u64 << 30;
    let buffer = unsafe {
        device.create_buffer(
            &vk::BufferCreateInfo::default()
                .size(space)
                .flags(vk::BufferCreateFlags::SPARSE_BINDING | vk::BufferCreateFlags::SPARSE_RESIDENCY)
                .usage(vk::BufferUsageFlags::TRANSFER_SRC | vk::BufferUsageFlags::TRANSFER_DST | vk::BufferUsageFlags::STORAGE_BUFFER),
            None,
        )
    };
    let buffer = match buffer {
        Ok(b) => b,
        Err(e) => {
            println!("RESULT: no 16 GB sparse buffer: {e:?}");
            return;
        }
    };
    let req = unsafe { device.get_buffer_memory_requirements(buffer) };
    println!("sparse buffer: alignment {:#x}, memory types {:#b}; imported memory types {:#b}; in common {:#b}", req.alignment, req.memory_type_bits, hp.memory_type_bits, req.memory_type_bits & hp.memory_type_bits);
    let common = req.memory_type_bits & hp.memory_type_bits;
    if common == 0 {
        println!("RESULT: the sparse buffer cannot be bound to imported memory (no memory type in common)");
        return;
    }
    let ty = common.trailing_zeros();
    println!("  memory type {ty}: {:?}", mem_props.memory_types[ty as usize].property_flags);
    let mut import = vk::ImportMemoryHostPointerInfoEXT::default().handle_type(handle_type).host_pointer(a.cast());
    let memory = unsafe { device.allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(PAGES * K).memory_type_index(ty).push_next(&mut import), None) };
    let memory = match memory {
        Ok(m) => m,
        Err(e) => {
            println!("RESULT: the section view not imported: {e:?}");
            return;
        }
    };
    println!("section view imported as device memory");

    // Bind: buffer pages 0, 1, 2 to section pages 5, 2, 7; page at 8 GB to 5.
    let binds: Vec<vk::SparseMemoryBind> = [(0u64, 5u64), (1, 2), (2, 7), ((8u64 << 30) / K, 5)]
        .iter()
        .map(|&(at, page)| vk::SparseMemoryBind::default().resource_offset(at * K).size(K).memory(memory).memory_offset(page * K))
        .collect();
    let buf_bind = [vk::SparseBufferMemoryBindInfo::default().buffer(buffer).binds(&binds)];
    let fence = unsafe { device.create_fence(&vk::FenceCreateInfo::default(), None) }.unwrap();
    let r = unsafe { device.queue_bind_sparse(queue, &[vk::BindSparseInfo::default().buffer_binds(&buf_bind)], fence) };
    println!("bind sparse: {r:?}");
    if r.is_err() {
        println!("RESULT: sparse binding onto imported memory refused");
        return;
    }
    unsafe { device.wait_for_fences(&[fence], true, u64::MAX) }.unwrap();

    // A host-visible readback buffer.
    let rb_size = 4 * K;
    let rb = unsafe { device.create_buffer(&vk::BufferCreateInfo::default().size(rb_size).usage(vk::BufferUsageFlags::TRANSFER_DST), None) }.unwrap();
    let rb_req = unsafe { device.get_buffer_memory_requirements(rb) };
    let hv = (0..mem_props.memory_type_count)
        .find(|&i| rb_req.memory_type_bits & (1 << i) != 0 && mem_props.memory_types[i as usize].property_flags.contains(vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT))
        .unwrap();
    let rb_mem = unsafe { device.allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(rb_req.size).memory_type_index(hv), None) }.unwrap();
    unsafe { device.bind_buffer_memory(rb, rb_mem, 0) }.unwrap();
    let rb_ptr = unsafe { device.map_memory(rb_mem, 0, rb_size, vk::MemoryMapFlags::empty()) }.unwrap() as *const u8;

    let pool = unsafe { device.create_command_pool(&vk::CommandPoolCreateInfo::default().queue_family_index(qf), None) }.unwrap();
    let cb = unsafe { device.allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(pool).command_buffer_count(1)) }.unwrap()[0];
    let run = |record: &dyn Fn(vk::CommandBuffer)| {
        unsafe {
            device.reset_fences(&[fence]).unwrap();
            device.begin_command_buffer(cb, &vk::CommandBufferBeginInfo::default()).unwrap();
            record(cb);
            device.end_command_buffer(cb).unwrap();
            let cbs = [cb];
            device.queue_submit(queue, &[vk::SubmitInfo::default().command_buffers(&cbs)], fence).unwrap();
            device.wait_for_fences(&[fence], true, u64::MAX).unwrap();
        }
    };
    // Read buffer pages 0, 1, 2 and the one at 8 GB.
    run(&|cb| unsafe {
        let regions = [
            vk::BufferCopy::default().src_offset(0).dst_offset(0).size(3 * K),
            vk::BufferCopy::default().src_offset(8u64 << 30).dst_offset(3 * K).size(K),
        ];
        device.cmd_copy_buffer(cb, buffer, rb, &regions);
    });
    let want = |page: u64| unsafe { std::slice::from_raw_parts(a.add((page * K) as usize), K as usize).to_vec() };
    let got = |i: u64| unsafe { std::slice::from_raw_parts(rb_ptr.add((i * K) as usize), K as usize).to_vec() };
    let ok = got(0) == want(5) && got(1) == want(2) && got(2) == want(7) && got(3) == want(5);
    println!("the card reads the scattered pages (and one 8 GB in): {ok}");
    // The CPU writes page 7 through view B; the card reads it through the buffer.
    unsafe { std::ptr::write_bytes(b.add((7 * K) as usize), 0x3c, 4096) };
    run(&|cb| unsafe { device.cmd_copy_buffer(cb, buffer, rb, &[vk::BufferCopy::default().src_offset(2 * K).dst_offset(0).size(4096)]) });
    let seen = unsafe { std::slice::from_raw_parts(rb_ptr, 4096) }.iter().all(|&x| x == 0x3c);
    println!("a write through the second CPU view seen by the card: {seen}");
    // The card writes buffer page 1 (section page 2); both CPU views see it.
    run(&|cb| unsafe { device.cmd_fill_buffer(cb, buffer, K + 256, 1024, 0xa5a5_a5a5) });
    let in_a = unsafe { std::slice::from_raw_parts(a.add((2 * K + 256) as usize), 1024) }.iter().all(|&x| x == 0xa5);
    let in_b = unsafe { std::slice::from_raw_parts(b.add((2 * K + 256) as usize), 1024) }.iter().all(|&x| x == 0xa5);
    println!("the card's write seen through view A: {in_a}, through view B: {in_b}");
    println!(
        "RESULT: {}",
        if ok && seen && in_a && in_b { "WORKS: shared section memory, scattered into a 16 GB sparse buffer, coherent both ways" } else { "partly: see above" }
    );
}
