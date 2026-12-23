#define _POSIX_C_SOURCE 200809L
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

#define MAX_CONNS 1024

static void set_nonblock(int fd) {
    int f = fcntl(fd, F_GETFL, 0);
    if (f >= 0) fcntl(fd, F_SETFL, f | O_NONBLOCK);
}

int main(int argc, char** argv) {
    int port = argc > 1 ? atoi(argv[1]) : 18080;
    signal(SIGPIPE, SIG_IGN);
    int sfd = socket(AF_INET, SOCK_STREAM, 0);
    if (sfd < 0) return 1;
    int opt = 1;
    setsockopt(sfd, SOL_SOCKET, SO_REUSEADDR, &opt, sizeof(opt));
    struct sockaddr_in addr;
    memset(&addr, 0, sizeof(addr));
    addr.sin_family = AF_INET;
    addr.sin_port = htons((uint16_t)port);
    inet_pton(AF_INET, "127.0.0.1", &addr.sin_addr);
    if (bind(sfd, (struct sockaddr*)&addr, sizeof(addr)) < 0) return 1;
    if (listen(sfd, 128) < 0) return 1;
    set_nonblock(sfd);

    static const char resp[] =
        "HTTP/1.1 200 OK\r\n"
        "Content-Type: text/plain\r\n"
        "Content-Length: 13\r\n"
        "Connection: keep-alive\r\n\r\n"
        "Hello, World!";
    static const size_t resp_len = sizeof(resp) - 1;

    struct pollfd pfds[MAX_CONNS + 1];
    pfds[0].fd = sfd;
    pfds[0].events = POLLIN;
    int nfds = 1;
    char buf[4096];

    for (;;) {
        int rc = poll(pfds, (nfds_t)nfds, 1000);
        if (rc < 0) {
            if (errno == EINTR) continue;
            break;
        }
        if (pfds[0].revents & POLLIN) {
            for (;;) {
                int cfd = accept(sfd, NULL, NULL);
                if (cfd < 0) break;
                if (nfds > MAX_CONNS) { close(cfd); continue; }
                set_nonblock(cfd);
                int one = 1;
                setsockopt(cfd, IPPROTO_TCP, TCP_NODELAY, &one, sizeof(one));
                pfds[nfds].fd = cfd;
                pfds[nfds].events = POLLIN;
                pfds[nfds].revents = 0;
                nfds++;
            }
        }
        for (int i = 1; i < nfds; ) {
            short ev = pfds[i].revents;
            int cfd = pfds[i].fd;
            if (ev & (POLLERR | POLLHUP | POLLNVAL)) {
                close(cfd);
                pfds[i] = pfds[--nfds];
                continue;
            }
            if (ev & POLLIN) {
                ssize_t n = recv(cfd, buf, sizeof(buf) - 1, 0);
                if (n <= 0) {
                    if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
                        i++;
                        continue;
                    }
                    close(cfd);
                    pfds[i] = pfds[--nfds];
                    continue;
                }
                buf[n] = '\0';
                if (strstr(buf, "\r\n\r\n") != NULL) {
                    send(cfd, resp, resp_len, 0);
                }
            }
            i++;
        }
    }
    return 0;
}
