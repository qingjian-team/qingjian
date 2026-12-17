import Darwin
import Darwin.malloc
import Foundation

enum MemoryProbe {
    /// 读取 Darwin task_vm_info.phys_footprint（MB）：iOS jetsam 强杀键盘扩展看的正是这项。
    static func physFootprintMB() -> Double {
        var info = task_vm_info_data_t()
        var count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size) / 4
        let kr: kern_return_t = withUnsafeMutablePointer(to: &info) {
            $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) {
                task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count)
            }
        }
        guard kr == KERN_SUCCESS else { return -1.0 }
        return Double(info.phys_footprint) / (1024.0 * 1024.0)
    }

    /// 主动归还 Apple `xzone_malloc` / `libmalloc` 延迟回收页，避免 `phys_footprint` 滞留在高位。
    @discardableResult
    static func reclaimMallocCaches() -> Int {
        Int(malloc_zone_pressure_relief(nil, 0))
    }
}
