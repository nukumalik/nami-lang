/* ===== nami_net.h — Thin cross-platform socket abstraction (POSIX / Winsock2) ===== */
#ifndef NAMI_NET_H
#define NAMI_NET_H

#ifdef _WIN32
  #ifndef _WIN32_WINNT
    #define _WIN32_WINNT 0x0600
  #endif
  #ifndef WIN32_LEAN_AND_MEAN
    #define WIN32_LEAN_AND_MEAN
  #endif
  #include <winsock2.h>
  #include <ws2tcpip.h>
  #include <windows.h>
  #include <errno.h>
  #include <stdbool.h>
  #include <stdint.h>

  typedef SOCKET nami_sock_t;
  #define NAMI_INVALID_SOCK INVALID_SOCKET
  #ifndef MSG_NOSIGNAL
    #define MSG_NOSIGNAL 0
  #endif

  static inline bool nami_sock_valid(nami_sock_t s) {
      return s != INVALID_SOCKET;
  }

  static inline int nami_net_init(void) {
      static LONG nami_wsa_state = 0; /* 0 = uninit, 1 = initing, 2 = done */
      for (;;) {
          LONG st = InterlockedCompareExchange(&nami_wsa_state, 1, 0);
          if (st == 2) return 0;
          if (st == 0) {
              WSADATA wsa;
              int rc = WSAStartup(MAKEWORD(2, 2), &wsa);
              if (rc != 0) {
                  InterlockedExchange(&nami_wsa_state, 0);
                  return rc;
              }
              InterlockedExchange(&nami_wsa_state, 2);
              return 0;
          }
          Sleep(0);
      }
  }

  static inline int nami_close_sock(nami_sock_t s) {
      return closesocket(s);
  }

  static inline int nami_set_nonblock(nami_sock_t s) {
      u_long mode = 1;
      return ioctlsocket(s, FIONBIO, &mode);
  }

  static inline int nami_net_last_errno(void) {
      int e = WSAGetLastError();
      switch (e) {
          case WSAEWOULDBLOCK: return EAGAIN;
          case WSAEINTR:       return EINTR;
          case WSAECONNRESET:  return ECONNRESET;
          case WSAECONNABORTED:return ECONNABORTED;
#ifdef WSAEPIPE
          case WSAEPIPE:       return EPIPE;
#endif
          case WSAETIMEDOUT:   return ETIMEDOUT;
          case WSAEINPROGRESS: return EINPROGRESS;
          case WSAEADDRINUSE:  return EADDRINUSE;
          case WSAEACCES:      return EACCES;
          default:             return e;
      }
  }

  static inline bool nami_net_would_block(int mapped_err) {
      return mapped_err == EAGAIN || mapped_err == EWOULDBLOCK;
  }

  typedef WSAPOLLFD nami_pollfd_t;

  static inline int nami_poll(nami_pollfd_t* fds, unsigned long nfds, int timeout_ms) {
      return WSAPoll(fds, nfds, timeout_ms);
  }

  static inline int nami_net_recv(nami_sock_t s, void* buf, size_t len, int flags) {
      int n = (len > 0x7FFFFFFFu) ? 0x7FFFFFFF : (int)len;
      return recv(s, (char*)buf, n, flags);
  }

  static inline int nami_net_send(nami_sock_t s, const void* buf, size_t len, int flags) {
      int n = (len > 0x7FFFFFFFu) ? 0x7FFFFFFF : (int)len;
      return send(s, (const char*)buf, n, flags);
  }

#else
  #if defined(__APPLE__) && !defined(_DARWIN_C_SOURCE)
    #define _DARWIN_C_SOURCE 1
  #endif
  #if defined(__linux__) && !defined(_DEFAULT_SOURCE)
    #define _DEFAULT_SOURCE 1
  #endif
  #ifndef _POSIX_C_SOURCE
    #define _POSIX_C_SOURCE 200809L
  #endif
  #include <errno.h>
  #include <fcntl.h>
  #include <netdb.h>
  #include <netinet/in.h>
  #include <netinet/tcp.h>
  #include <poll.h>
  #if defined(__linux__)
    #include <sys/epoll.h>
    #define NAMI_HAS_EPOLL 1
  #elif defined(__APPLE__) || defined(__FreeBSD__) || defined(__OpenBSD__) || defined(__NetBSD__)
    #include <sys/event.h>
    #define NAMI_HAS_KQUEUE 1
  #endif
  #include <stdbool.h>
  #include <stdint.h>
  #include <sys/socket.h>
  #include <sys/types.h>
  #include <time.h>
  #include <unistd.h>

  typedef int nami_sock_t;
  #define NAMI_INVALID_SOCK (-1)
  #ifndef MSG_NOSIGNAL
    #define MSG_NOSIGNAL 0
  #endif

  static inline bool nami_sock_valid(nami_sock_t s) {
      return s >= 0;
  }

  static inline int nami_net_init(void) {
      return 0;
  }

  static inline int nami_close_sock(nami_sock_t s) {
      return close(s);
  }

  static inline int nami_set_nonblock(nami_sock_t s) {
      int flags = fcntl(s, F_GETFL, 0);
      if (flags < 0) return -1;
      return fcntl(s, F_SETFL, flags | O_NONBLOCK);
  }

  static inline int nami_net_last_errno(void) {
      return errno;
  }

  static inline bool nami_net_would_block(int err) {
      return err == EAGAIN || err == EWOULDBLOCK;
  }

  typedef struct pollfd nami_pollfd_t;

  static inline int nami_poll(nami_pollfd_t* fds, unsigned long nfds, int timeout_ms) {
      return poll(fds, (nfds_t)nfds, timeout_ms);
  }

  static inline ssize_t nami_net_recv(nami_sock_t s, void* buf, size_t len, int flags) {
      return recv(s, buf, len, flags);
  }

  static inline ssize_t nami_net_send(nami_sock_t s, const void* buf, size_t len, int flags) {
      return send(s, buf, len, flags);
  }
#endif

#endif /* NAMI_NET_H */
