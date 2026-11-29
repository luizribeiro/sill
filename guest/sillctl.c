#define _GNU_SOURCE
#include <err.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/file.h>
#include <sys/io.h>
#include <sys/stat.h>
#include <unistd.h>

enum {
    COMMAND_PORT = 0x5e0,
    STATUS_PORT = COMMAND_PORT + 4,
    PEER_STATUS_PORT = STATUS_PORT + 4,
    PORT_COUNT = 12,
    ABI_VERSION = 1,
    APPLICATION_MAX_ID = 2,
    CREATE = 1,
    STOP = 2,
    ACCEPTED = 1,
    INVALID_COMMAND = 2,
    INVALID_STATE = 3,
};

static const char *const states[] = {"empty", "starting", "running", "stopped", "failed"};

static unsigned field(uint32_t word, unsigned byte)
{
    return (word >> (byte * 8)) & 0xff;
}

static int lock_lifecycle(void)
{
    int fd = open("/dev/.sillctl-lock", O_RDWR | O_CREAT | O_CLOEXEC | O_NOFOLLOW, 0600);
    if (fd < 0)
        err(1, "open lifecycle lock");

    struct stat lock;
    if (fstat(fd, &lock) < 0)
        err(1, "inspect lifecycle lock");
    if (!S_ISREG(lock.st_mode) || lock.st_uid != 0 || (lock.st_mode & 0077) != 0)
        errx(1, "invalid lifecycle lock");
    if (flock(fd, LOCK_EX | LOCK_NB) < 0)
        err(1, "acquire lifecycle lock");
    return fd;
}

static unsigned check_reply(uint32_t reply)
{
    if (field(reply, 0) != ABI_VERSION || field(reply, 3) != 0)
        errx(1, "invalid lifecycle reply");
    unsigned result = field(reply, 1);
    if (result == INVALID_COMMAND)
        errx(1, "invalid lifecycle command");
    if (result == INVALID_STATE)
        errx(1, "invalid lifecycle state");
    unsigned id = field(reply, 2);
    if (result != ACCEPTED || id == 0 || id > APPLICATION_MAX_ID)
        errx(1, "invalid lifecycle reply");
    return id;
}

int main(int argc, char **argv)
{
    unsigned requested = 0;
    if (argc == 3 && (argv[2][0] == '1' || argv[2][0] == '2') && argv[2][1] == '\0')
        requested = (unsigned)(argv[2][0] - '0');

    uint32_t command;
    if ((argc == 2 || requested != 0) && strcmp(argv[1], "status") == 0) {
        command = 0;
    } else if ((argc == 2 || requested != 0) && strcmp(argv[1], "create") == 0) {
        command = ((uint32_t)requested << 8) | CREATE;
    } else if (requested != 0 && strcmp(argv[1], "stop") == 0) {
        command = ((uint32_t)requested << 8) | STOP;
    } else {
        errx(2, "usage: sillctl status [ID] | create [ID] | stop ID");
    }
    if (geteuid() != 0)
        errx(1, "requires guest root with CAP_SYS_RAWIO");

    int lock = lock_lifecycle();
    if (ioperm(COMMAND_PORT, PORT_COUNT, 1) < 0)
        err(1, "enable lifecycle I/O (requires CAP_SYS_RAWIO)");

    uint32_t status = inl(command == 0 && requested == 2 ? PEER_STATUS_PORT : STATUS_PORT);
    unsigned state = field(status, 1);
    unsigned id = field(status, 2);
    if (field(status, 0) != ABI_VERSION || state >= sizeof(states) / sizeof(states[0]) ||
        id > APPLICATION_MAX_ID)
        errx(1, "lifecycle ABI unavailable or incompatible");

    if (command == 0) {
        if (requested != 0 && id != 0 && requested != id)
            errx(1, "mismatched lifecycle status ID");
        printf("state=%s id=%u reason=%u\n", states[state], id, field(status, 3));
    } else {
        outl(command, COMMAND_PORT);
        id = check_reply(inl(COMMAND_PORT));
        if (requested != 0 && id != requested)
            errx(1, "mismatched lifecycle reply ID");
        printf("%s accepted id=%u\n", argv[1], id);
    }
    close(lock);
    return 0;
}
