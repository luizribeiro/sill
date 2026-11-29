#include <asm/e820/api.h>
#include <linux/container_of.h>
#include <linux/fs.h>
#include <linux/ioport.h>
#include <linux/miscdevice.h>
#include <linux/mm.h>
#include <linux/module.h>
#include <linux/sizes.h>

#define MAILBOX_BASE 0x0ffef000UL
#define MAILBOX_SIZE (SZ_4K + SZ_64K)
#define PEER_MAILBOX_BASE (MAILBOX_BASE - MAILBOX_SIZE)
#define MAILBOX_END (MAILBOX_BASE + MAILBOX_SIZE)

struct sill_mailbox {
	unsigned long base;
	struct miscdevice device;
};

static bool peer;
module_param(peer, bool, 0400);
MODULE_PARM_DESC(peer, "Expose the second reserved Sill storage mailbox");

static int sill_storage_mmap(struct file *file, struct vm_area_struct *vma)
{
	struct miscdevice *device = file->private_data;
	struct sill_mailbox *mailbox = container_of(device, struct sill_mailbox,
						  device);

	if (vma->vm_pgoff || vma->vm_end - vma->vm_start != MAILBOX_SIZE)
		return -EINVAL;
	if (!(vma->vm_flags & VM_SHARED) || (vma->vm_flags & VM_EXEC))
		return -EACCES;

	vm_flags_clear(vma, VM_MAYEXEC);
	return remap_pfn_range(vma, vma->vm_start, mailbox->base >> PAGE_SHIFT,
			       MAILBOX_SIZE, vma->vm_page_prot);
}

static const struct file_operations sill_storage_fops = {
	.owner = THIS_MODULE,
	.mmap = sill_storage_mmap,
};

static struct sill_mailbox mailboxes[] = {
	{
		.base = MAILBOX_BASE,
		.device = {
			.minor = MISC_DYNAMIC_MINOR,
			.name = "sill-storage",
			.fops = &sill_storage_fops,
			.mode = 0600,
		},
	},
	{
		.base = PEER_MAILBOX_BASE,
		.device = {
			.minor = MISC_DYNAMIC_MINOR,
			.name = "sill-storage-peer",
			.fops = &sill_storage_fops,
			.mode = 0600,
		},
	},
};

static bool mailboxes_are_reserved(u64 base)
{
	u64 address;

	/* Reserved E820 ranges need not appear in iomem without PCI initialization. */
	if (e820__mapped_any(base, MAILBOX_END, E820_TYPE_RAM) ||
	    e820__mapped_any(base - 1, base, E820_TYPE_RESERVED) ||
	    e820__mapped_any(MAILBOX_END, MAILBOX_END + 1, E820_TYPE_RESERVED))
		return false;

	for (address = base; address < MAILBOX_END; address++) {
		if (!e820__mapped_any(address, address + 1, E820_TYPE_RESERVED))
			return false;
	}
	return true;
}

static void release_mailboxes(unsigned int claimed, unsigned int registered)
{
	while (registered)
		misc_deregister(&mailboxes[--registered].device);
	while (claimed)
		release_mem_region(mailboxes[--claimed].base, MAILBOX_SIZE);
}

static int __init sill_storage_init(void)
{
	unsigned int count = peer ? ARRAY_SIZE(mailboxes) : 1;
	unsigned int claimed = 0, registered = 0;
	int error;

	if (!mailboxes_are_reserved(peer ? PEER_MAILBOX_BASE : MAILBOX_BASE))
		return -ENODEV;

	for (; claimed < count; claimed++) {
		struct sill_mailbox *mailbox = &mailboxes[claimed];

		if (!request_mem_region(mailbox->base, MAILBOX_SIZE,
					mailbox->device.name)) {
			error = -ENODEV;
			goto fail;
		}
	}
	for (; registered < count; registered++) {
		error = misc_register(&mailboxes[registered].device);
		if (error)
			goto fail;
	}
	return 0;

fail:
	release_mailboxes(claimed, registered);
	return error;
}

static void __exit sill_storage_exit(void)
{
	unsigned int count = peer ? ARRAY_SIZE(mailboxes) : 1;

	release_mailboxes(count, count);
}

module_init(sill_storage_init);
module_exit(sill_storage_exit);
MODULE_LICENSE("GPL");
MODULE_DESCRIPTION("Sill driver VM storage mailbox");
