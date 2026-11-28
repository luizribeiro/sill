#include <asm/e820/api.h>
#include <linux/fs.h>
#include <linux/ioport.h>
#include <linux/miscdevice.h>
#include <linux/mm.h>
#include <linux/module.h>
#include <linux/sizes.h>

#define MAILBOX_BASE 0x0ffef000UL
#define MAILBOX_SIZE (SZ_4K + SZ_64K)
#define MAILBOX_END (MAILBOX_BASE + MAILBOX_SIZE)

static int sill_storage_mmap(struct file *file, struct vm_area_struct *vma)
{
	if (vma->vm_pgoff || vma->vm_end - vma->vm_start != MAILBOX_SIZE)
		return -EINVAL;
	if (!(vma->vm_flags & VM_SHARED) || (vma->vm_flags & VM_EXEC))
		return -EACCES;

	vm_flags_clear(vma, VM_MAYEXEC);
	return remap_pfn_range(vma, vma->vm_start, MAILBOX_BASE >> PAGE_SHIFT,
			       MAILBOX_SIZE, vma->vm_page_prot);
}

static const struct file_operations sill_storage_fops = {
	.owner = THIS_MODULE,
	.mmap = sill_storage_mmap,
};

static struct miscdevice sill_storage = {
	.minor = MISC_DYNAMIC_MINOR,
	.name = "sill-storage",
	.fops = &sill_storage_fops,
	.mode = 0600,
};

static bool mailbox_is_reserved(void)
{
	u64 address;

	/* Reserved E820 ranges need not appear in iomem without PCI initialization. */
	if (e820__mapped_any(MAILBOX_BASE, MAILBOX_END, E820_TYPE_RAM) ||
	    e820__mapped_any(MAILBOX_BASE - 1, MAILBOX_BASE, E820_TYPE_RESERVED) ||
	    e820__mapped_any(MAILBOX_END, MAILBOX_END + 1, E820_TYPE_RESERVED))
		return false;

	for (address = MAILBOX_BASE; address < MAILBOX_END; address++) {
		if (!e820__mapped_any(address, address + 1, E820_TYPE_RESERVED))
			return false;
	}
	return true;
}

static int __init sill_storage_init(void)
{
	int error;

	if (!mailbox_is_reserved() ||
	    !request_mem_region(MAILBOX_BASE, MAILBOX_SIZE, sill_storage.name))
		return -ENODEV;

	error = misc_register(&sill_storage);
	if (error)
		release_mem_region(MAILBOX_BASE, MAILBOX_SIZE);
	return error;
}

static void __exit sill_storage_exit(void)
{
	misc_deregister(&sill_storage);
	release_mem_region(MAILBOX_BASE, MAILBOX_SIZE);
}

module_init(sill_storage_init);
module_exit(sill_storage_exit);
MODULE_LICENSE("GPL");
MODULE_DESCRIPTION("Sill driver VM storage mailbox");
