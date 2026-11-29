#include <err.h>
#include <fcntl.h>
#include <stdint.h>
#include <sys/mman.h>
#include <unistd.h>

#define SIZE 0x11000

static void reject_map(int file, size_t size, int protection, int flags, off_t offset)
{
    if (mmap(NULL, size, protection, flags, file, offset) != MAP_FAILED)
        errx(1, "unexpected mailbox mapping");
}

static volatile uint8_t *map(const char *path)
{
    int file = open(path, O_RDWR);
    if (file < 0)
        err(1, "open %s", path);

    reject_map(file, SIZE - 4096, PROT_READ, MAP_SHARED, 0);
    reject_map(file, SIZE, PROT_READ, MAP_SHARED, 4096);
    reject_map(file, SIZE, PROT_READ, MAP_PRIVATE, 0);
    reject_map(file, SIZE, PROT_EXEC, MAP_SHARED, 0);

    void *memory = mmap(NULL, SIZE, PROT_READ | PROT_WRITE, MAP_SHARED, file, 0);
    if (memory == MAP_FAILED)
        err(1, "map %s", path);
    if (mprotect(memory, SIZE, PROT_READ | PROT_EXEC) == 0)
        errx(1, "made mailbox mapping executable");
    close(file);
    return memory;
}

int main(int argc, char **argv)
{
    if (argc != 2 && argc != 3)
        errx(1, "expected one or two mailbox devices");
    volatile uint8_t *primary = map(argv[1]);
    primary[0] = 0x19;
    primary[SIZE - 1] = 0x2a;
    if (argc == 3) {
        volatile uint8_t *peer = map(argv[2]);
        peer[0] = 0x3b;
        peer[SIZE - 1] = 0x4c;
        if (peer[0] != 0x3b || peer[SIZE - 1] != 0x4c)
            errx(1, "peer mailbox did not retain its data");
    }
    if (primary[0] != 0x19 || primary[SIZE - 1] != 0x2a)
        errx(1, "primary mailbox did not retain its data");
    return 0;
}
